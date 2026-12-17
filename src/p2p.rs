use crate::chess_rules::{apply_uci_move, build_pgn, inspect_position, position_to_fen, PositionState};
use crate::openings::classify_opening;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use iroh::endpoint::{presets, RecvStream, SendStream};
use iroh::Endpoint;
use iroh_base::{EndpointAddr, SecretKey};
use rand::Rng;
use serde::{Deserialize, Serialize};
use shakmaty::Chess;
use sqlx::{Row, SqlitePool};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::sync::{broadcast, mpsc, oneshot, Mutex, RwLock};
use tracing::{info, warn};
use uuid::Uuid;

pub const CHESS_ALPN: &[u8] = b"/dubrovnik-chess/p2p/1";
pub const INVITE_PREFIX: &str = "chess-invite:v1:";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvitePayload {
    pub version: u8,
    pub name: String,
    pub token: String,
    pub addr: EndpointAddr,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct P2pStatus {
    pub endpoint_id: String,
    pub display_name: String,
    pub hosting_open: bool,
    pub invite_address: String,
    pub relay_connected: bool,
    pub direct_addr_count: usize,
    pub active_match: Option<LiveMatchView>,
    pub pending_incoming: Vec<IncomingChallengeView>,
    pub pending_outgoing: Option<OutgoingChallengeView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FriendRow {
    pub id: String,
    pub alias: String,
    pub endpoint_id: String,
    pub invite_address: String,
    pub last_seen_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PingResult {
    pub online: bool,
    pub hosting_open: bool,
    pub display_name: Option<String>,
    pub latency_ms: u64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IncomingChallengeView {
    pub match_id: String,
    pub challenger_name: String,
    pub challenger_endpoint_id: String,
    pub host_color: String,
    pub time_control_secs: u64,
    pub increment_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutgoingChallengeView {
    pub match_id: String,
    pub peer_name: String,
    pub local_color: String,
    pub time_control_secs: u64,
    pub increment_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub sender: String,
    pub text: String,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveMatchView {
    pub match_id: String,
    pub peer_name: String,
    pub peer_endpoint_id: String,
    pub local_name: String,
    pub local_color: String, // "white" | "black"
    pub white_name: String,
    pub black_name: String,
    pub time_control_secs: u64,
    pub increment_secs: u64,
    pub white_ms: u64,
    pub black_ms: u64,
    pub status: String, // "active" | "finished" | "disconnected"
    pub result: String, // "*" | "1-0" | "0-1" | "1/2-1/2"
    pub result_reason: Option<String>,
    pub draw_offer_from: Option<String>, // "local" | "peer"
    pub rematch_offer_from: Option<String>,
    pub fen: String,
    pub last_move_uci: Option<String>,
    pub moves_uci: Vec<String>,
    pub moves_san: Vec<String>,
    pub chat: Vec<ChatMessage>,
    pub position: PositionState,
    pub saved_game_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum P2pUiEvent {
    StatusChanged { hosting_open: bool, invite_address: String },
    IncomingChallenge { challenge: IncomingChallengeView },
    ChallengeCleared { match_id: String, reason: String },
    MatchUpdate { match_view: LiveMatchView },
    ChatMessage { match_id: String, message: ChatMessage },
    Toast { level: String, message: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum WireMsg {
    Ping {
        token: String,
    },
    Pong {
        display_name: String,
        hosting_open: bool,
        endpoint_id: String,
        authorized: bool,
    },
    Challenge {
        match_id: String,
        token: String,
        challenger_name: String,
        challenger_color: String, // "white" | "black"
        time_control_secs: u64,
        increment_secs: u64,
    },
    ChallengeAccepted {
        match_id: String,
        host_name: String,
    },
    ChallengeDeclined {
        match_id: String,
        reason: String,
    },
    Move {
        match_id: String,
        #[serde(default)]
        ply: Option<usize>,
        uci: String,
        white_ms: u64,
        black_ms: u64,
    },
    Chat {
        match_id: String,
        sender: String,
        text: String,
    },
    DrawOffer {
        match_id: String,
    },
    DrawAccept {
        match_id: String,
    },
    DrawDecline {
        match_id: String,
    },
    Resign {
        match_id: String,
    },
    RematchOffer {
        match_id: String,
    },
    RematchAccept {
        match_id: String,
        new_match_id: String,
    },
}

struct PendingChallengeEntry {
    view: IncomingChallengeView,
    responder: oneshot::Sender<bool>,
}

struct ActiveMatchRuntime {
    view: LiveMatchView,
    last_move_instant: Instant,
    outbound_tx: mpsc::UnboundedSender<WireMsg>,
}

struct IdentityState {
    display_name: String,
    invite_token: String,
    hosting_open: bool,
}

#[derive(Clone)]
pub struct P2pManager {
    endpoint: Endpoint,
    pool: SqlitePool,
    identity: Arc<RwLock<IdentityState>>,
    pending_incoming: Arc<Mutex<HashMap<String, PendingChallengeEntry>>>,
    pending_outgoing: Arc<Mutex<Option<OutgoingChallengeView>>>,
    active_match: Arc<Mutex<Option<ActiveMatchRuntime>>>,
    events_tx: broadcast::Sender<P2pUiEvent>,
}

impl P2pManager {
    pub async fn new(pool: SqlitePool, initial_display_name: Option<String>) -> Result<Self, String> {
        let (secret_key, invite_token, hosting_open, display_name) =
            load_or_create_identity(&pool, initial_display_name).await?;

        let endpoint = Endpoint::builder(presets::N0)
            .secret_key(secret_key)
            .alpns(vec![CHESS_ALPN.to_vec()])
            .bind()
            .await
            .map_err(|e| format!("Failed binding Iroh P2P endpoint: {e}"))?;

        // Give relay / local address discovery a brief moment without blocking startup if offline
        let _ = tokio::time::timeout(Duration::from_millis(2500), endpoint.online()).await;

        let (events_tx, _) = broadcast::channel(128);

        let mgr = Self {
            endpoint: endpoint.clone(),
            pool,
            identity: Arc::new(RwLock::new(IdentityState {
                display_name,
                invite_token,
                hosting_open,
            })),
            pending_incoming: Arc::new(Mutex::new(HashMap::new())),
            pending_outgoing: Arc::new(Mutex::new(None)),
            active_match: Arc::new(Mutex::new(None)),
            events_tx,
        };

        info!("Iroh P2P endpoint bound: {}", endpoint.id());

        // Spawn background accept loop
        let accept_mgr = mgr.clone();
        tokio::spawn(async move {
            accept_mgr.accept_loop().await;
        });

        Ok(mgr)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<P2pUiEvent> {
        self.events_tx.subscribe()
    }

    pub fn endpoint_id(&self) -> String {
        self.endpoint.id().to_string()
    }

    pub async fn build_invite_address(&self) -> String {
        let id = self.identity.read().await;
        let payload = InvitePayload {
            version: 1,
            name: id.display_name.clone(),
            token: id.invite_token.clone(),
            addr: self.endpoint.addr(),
        };
        let bytes = serde_json::to_vec(&payload).unwrap_or_default();
        format!("{}{}", INVITE_PREFIX, URL_SAFE_NO_PAD.encode(bytes))
    }

    pub fn parse_invite_address(raw: &str) -> Result<InvitePayload, String> {
        let trimmed = raw.trim();
        let b64 = trimmed
            .strip_prefix(INVITE_PREFIX)
            .ok_or_else(|| format!("Invite must start with '{}'", INVITE_PREFIX))?;
        let bytes = URL_SAFE_NO_PAD
            .decode(b64)
            .map_err(|e| format!("Invalid invite encoding: {e}"))?;
        let payload: InvitePayload =
            serde_json::from_slice(&bytes).map_err(|e| format!("Invalid invite payload: {e}"))?;
        if payload.version != 1 {
            return Err(format!("Unsupported invite version {}", payload.version));
        }
        Ok(payload)
    }

    pub async fn status(&self) -> P2pStatus {
        let invite_address = self.build_invite_address().await;
        let id = self.identity.read().await;
        let addr = self.endpoint.addr();
        let relay_connected = addr.relay_urls().next().is_some();
        let direct_addr_count = addr.ip_addrs().count();

        let active_match = self.active_match_view().await;
        let pending_incoming = self
            .pending_incoming
            .lock()
            .await
            .values()
            .map(|e| e.view.clone())
            .collect();
        let pending_outgoing = self.pending_outgoing.lock().await.clone();

        P2pStatus {
            endpoint_id: self.endpoint.id().to_string(),
            display_name: id.display_name.clone(),
            hosting_open: id.hosting_open,
            invite_address,
            relay_connected,
            direct_addr_count,
            active_match,
            pending_incoming,
            pending_outgoing,
        }
    }

    pub async fn active_match_view(&self) -> Option<LiveMatchView> {
        let guard = self.active_match.lock().await;
        guard.as_ref().map(|rt| {
            let mut v = rt.view.clone();
            apply_elapsed_clock(&mut v, rt.last_move_instant);
            v
        })
    }

    pub async fn set_hosting_open(&self, open: bool) -> Result<P2pStatus, String> {
        {
            let mut id = self.identity.write().await;
            id.hosting_open = open;
        }
        sqlx::query("UPDATE p2p_identity SET hosting_open = ? WHERE id = 1")
            .bind(if open { 1 } else { 0 })
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;

        let st = self.status().await;
        let _ = self.events_tx.send(P2pUiEvent::StatusChanged {
            hosting_open: st.hosting_open,
            invite_address: st.invite_address.clone(),
        });
        Ok(st)
    }

    pub async fn set_display_name(&self, name: &str) -> Result<P2pStatus, String> {
        let clean = name.trim();
        if clean.is_empty() {
            return Err("Display name cannot be empty".to_string());
        }
        {
            let mut id = self.identity.write().await;
            id.display_name = clean.to_string();
        }
        sqlx::query("UPDATE p2p_identity SET display_name = ? WHERE id = 1")
            .bind(clean)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        sqlx::query("UPDATE user_profile SET display_name = ? WHERE id = 1")
            .bind(clean)
            .execute(&self.pool)
            .await
            .ok();

        Ok(self.status().await)
    }

    pub async fn rotate_invite_token(&self) -> Result<P2pStatus, String> {
        let new_token = random_hex_token(12);
        {
            let mut id = self.identity.write().await;
            id.invite_token = new_token.clone();
        }
        sqlx::query("UPDATE p2p_identity SET invite_token = ? WHERE id = 1")
            .bind(&new_token)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;

        let st = self.status().await;
        let _ = self.events_tx.send(P2pUiEvent::StatusChanged {
            hosting_open: st.hosting_open,
            invite_address: st.invite_address.clone(),
        });
        Ok(st)
    }

    pub async fn list_friends(&self) -> Result<Vec<FriendRow>, String> {
        let rows = sqlx::query(
            "SELECT id, alias, endpoint_id, invite_address, last_seen_at, created_at FROM p2p_friends ORDER BY created_at DESC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(rows
            .into_iter()
            .map(|r| FriendRow {
                id: r.get("id"),
                alias: r.get("alias"),
                endpoint_id: r.get("endpoint_id"),
                invite_address: r.get("invite_address"),
                last_seen_at: r.get("last_seen_at"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    pub async fn add_friend(
        &self,
        alias: Option<String>,
        invite_address: &str,
    ) -> Result<FriendRow, String> {
        let parsed = Self::parse_invite_address(invite_address)?;
        let ep_id = parsed.addr.id.to_string();
        if ep_id == self.endpoint.id().to_string() {
            return Err("That is your own invite address — share it with a friend!".to_string());
        }
        let label = alias
            .map(|a| a.trim().to_string())
            .filter(|a| !a.is_empty())
            .unwrap_or(parsed.name);

        let id = Uuid::new_v4().to_string();
        sqlx::query(
            r#"INSERT INTO p2p_friends (id, alias, endpoint_id, invite_address)
               VALUES (?, ?, ?, ?)
               ON CONFLICT(endpoint_id) DO UPDATE SET alias = excluded.alias, invite_address = excluded.invite_address"#,
        )
        .bind(&id)
        .bind(&label)
        .bind(&ep_id)
        .bind(invite_address.trim())
        .execute(&self.pool)
        .await
        .map_err(|e| format!("DB error saving friend: {e}"))?;

        let row = sqlx::query(
            "SELECT id, alias, endpoint_id, invite_address, last_seen_at, created_at FROM p2p_friends WHERE endpoint_id = ?",
        )
        .bind(&ep_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(FriendRow {
            id: row.get("id"),
            alias: row.get("alias"),
            endpoint_id: row.get("endpoint_id"),
            invite_address: row.get("invite_address"),
            last_seen_at: row.get("last_seen_at"),
            created_at: row.get("created_at"),
        })
    }

    pub async fn delete_friend(&self, friend_id: &str) -> Result<(), String> {
        sqlx::query("DELETE FROM p2p_friends WHERE id = ?")
            .bind(friend_id)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub async fn ping_friend_by_id(&self, friend_id: &str) -> Result<PingResult, String> {
        let row = sqlx::query("SELECT invite_address FROM p2p_friends WHERE id = ?")
            .bind(friend_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Friend not found".to_string())?;

        let invite: String = row.get("invite_address");
        let res = self.ping_invite(&invite).await;
        if res.online {
            sqlx::query("UPDATE p2p_friends SET last_seen_at = datetime('now') WHERE id = ?")
                .bind(friend_id)
                .execute(&self.pool)
                .await
                .ok();
        }
        Ok(res)
    }

    pub async fn ping_invite(&self, invite_address: &str) -> PingResult {
        let started = Instant::now();
        let parsed = match Self::parse_invite_address(invite_address) {
            Ok(p) => p,
            Err(e) => {
                return PingResult {
                    online: false,
                    hosting_open: false,
                    display_name: None,
                    latency_ms: 0,
                    error: Some(e),
                }
            }
        };

        let fut = async {
            let conn = self
                .endpoint
                .connect(parsed.addr.clone(), CHESS_ALPN)
                .await
                .map_err(|e| format!("Connection failed: {e}"))?;
            let (mut send, mut recv) = conn
                .open_bi()
                .await
                .map_err(|e| format!("Stream open failed: {e}"))?;
            write_wire_msg(
                &mut send,
                &WireMsg::Ping {
                    token: parsed.token.clone(),
                },
            )
            .await?;
            let reply = read_wire_msg(&mut recv).await?;
            conn.close(0u32.into(), b"ping done");
            Ok::<WireMsg, String>(reply)
        };

        match tokio::time::timeout(Duration::from_secs(6), fut).await {
            Ok(Ok(WireMsg::Pong {
                display_name,
                hosting_open,
                authorized,
                ..
            })) => PingResult {
                online: true,
                hosting_open: hosting_open && authorized,
                display_name: Some(display_name),
                latency_ms: started.elapsed().as_millis() as u64,
                error: if !authorized {
                    Some("Invite was revoked — ask your friend for a fresh invite address.".into())
                } else if !hosting_open {
                    Some("Friend is online, but their board is currently closed.".into())
                } else {
                    None
                },
            },
            Ok(Ok(_)) => PingResult {
                online: false,
                hosting_open: false,
                display_name: None,
                latency_ms: started.elapsed().as_millis() as u64,
                error: Some("Unexpected protocol reply".into()),
            },
            Ok(Err(e)) => PingResult {
                online: false,
                hosting_open: false,
                display_name: None,
                latency_ms: started.elapsed().as_millis() as u64,
                error: Some(e),
            },
            Err(_) => PingResult {
                online: false,
                hosting_open: false,
                display_name: None,
                latency_ms: started.elapsed().as_millis() as u64,
                error: Some("Connection timed out (peer offline or unreachable)".into()),
            },
        }
    }

    /// Sends a live chess challenge over an encrypted Iroh QUIC stream.
    /// Returns immediately once the challenge is delivered (and keeps the stream open awaiting accept/decline!).
    pub async fn send_challenge(
        &self,
        invite_address: &str,
        preferred_color: &str, // "white" | "black" | "random"
        time_control_secs: u64,
        increment_secs: u64,
    ) -> Result<OutgoingChallengeView, String> {
        let parsed = Self::parse_invite_address(invite_address)?;
        if parsed.addr.id == self.endpoint.id() {
            return Err("You cannot challenge your own endpoint".to_string());
        }

        let local_color = match preferred_color {
            "white" => "white",
            "black" => "black",
            _ => {
                if rand::thread_rng().gen_bool(0.5) {
                    "white"
                } else {
                    "black"
                }
            }
        }
        .to_string();

        let local_name = self.identity.read().await.display_name.clone();
        let match_id = Uuid::new_v4().to_string();

        let conn = tokio::time::timeout(
            Duration::from_secs(10),
            self.endpoint.connect(parsed.addr.clone(), CHESS_ALPN),
        )
        .await
        .map_err(|_| "Timed out connecting to friend's computer".to_string())?
        .map_err(|e| format!("Failed connecting to friend: {e}"))?;

        let (mut send, mut recv) = conn
            .open_bi()
            .await
            .map_err(|e| format!("Failed opening encrypted stream: {e}"))?;

        write_wire_msg(
            &mut send,
            &WireMsg::Challenge {
                match_id: match_id.clone(),
                token: parsed.token.clone(),
                challenger_name: local_name.clone(),
                challenger_color: local_color.clone(),
                time_control_secs,
                increment_secs,
            },
        )
        .await?;

        let outgoing = OutgoingChallengeView {
            match_id: match_id.clone(),
            peer_name: parsed.name.clone(),
            local_color: local_color.clone(),
            time_control_secs,
            increment_secs,
        };
        *self.pending_outgoing.lock().await = Some(outgoing.clone());

        let mgr = self.clone();
        let peer_ep = parsed.addr.id.to_string();
        let peer_fallback_name = parsed.name.clone();

        // Spawn task waiting for host's Accept/Decline and then running the live match loop!
        tokio::spawn(async move {
            let reply = tokio::time::timeout(Duration::from_secs(90), read_wire_msg(&mut recv)).await;
            *mgr.pending_outgoing.lock().await = None;

            match reply {
                Ok(Ok(WireMsg::ChallengeAccepted {
                    match_id: mid,
                    host_name,
                })) => {
                    let peer_name = if host_name.trim().is_empty() {
                        peer_fallback_name
                    } else {
                        host_name
                    };
                    mgr.start_live_match(
                        conn,
                        send,
                        recv,
                        mid,
                        peer_ep,
                        peer_name,
                        local_name,
                        local_color,
                        time_control_secs,
                        increment_secs,
                    )
                    .await;
                }
                Ok(Ok(WireMsg::ChallengeDeclined { match_id: mid, reason })) => {
                    let _ = mgr.events_tx.send(P2pUiEvent::ChallengeCleared {
                        match_id: mid,
                        reason: reason.clone(),
                    });
                    let _ = mgr.events_tx.send(P2pUiEvent::Toast {
                        level: "warn".into(),
                        message: format!("Challenge declined: {}", reason),
                    });
                    conn.close(0u32.into(), b"declined");
                }
                _ => {
                    let _ = mgr.events_tx.send(P2pUiEvent::ChallengeCleared {
                        match_id: match_id.clone(),
                        reason: "Challenge expired or peer disconnected".into(),
                    });
                    let _ = mgr.events_tx.send(P2pUiEvent::Toast {
                        level: "warn".into(),
                        message: "Challenge timed out or was cancelled.".into(),
                    });
                    conn.close(0u32.into(), b"timeout");
                }
            }
        });

        Ok(outgoing)
    }

    pub async fn respond_to_challenge(&self, match_id: &str, accept: bool) -> Result<(), String> {
        let entry = self
            .pending_incoming
            .lock()
            .await
            .remove(match_id)
            .ok_or_else(|| "Challenge no longer pending".to_string())?;
        let _ = entry.responder.send(accept);
        Ok(())
    }

    pub async fn submit_local_move(
        &self,
        match_id: &str,
        uci: &str,
        expected_ply: Option<usize>,
    ) -> Result<LiveMatchView, String> {
        let mut guard = self.active_match.lock().await;
        let rt = guard
            .as_mut()
            .ok_or_else(|| "No active P2P match".to_string())?;
        if rt.view.match_id != match_id {
            return Err("Match ID mismatch".to_string());
        }
        if rt.view.status != "active" {
            return Err("Match has already finished".to_string());
        }
        let current_ply = rt.view.moves_uci.len();
        if let Some(exp) = expected_ply {
            if exp != current_ply {
                return Err(format!(
                    "CONFLICT: Stale move submission (expected ply {}, board is at ply {})",
                    exp, current_ply
                ));
            }
        }
        if rt.view.position.turn != rt.view.local_color {
            return Err("Wait for your friend's move!".to_string());
        }

        // Update clocks before applying move
        apply_elapsed_clock(&mut rt.view, rt.last_move_instant);
        if rt.view.time_control_secs > 0 {
            if rt.view.local_color == "white" {
                rt.view.white_ms = rt.view.white_ms.saturating_add(rt.view.increment_secs * 1000);
            } else {
                rt.view.black_ms = rt.view.black_ms.saturating_add(rt.view.increment_secs * 1000);
            }
        }

        let (next_pos, _, san) =
            apply_uci_move(&rt.view.fen, uci).map_err(|e| e.to_string())?;
        rt.view.fen = position_to_fen(&next_pos);
        rt.view.last_move_uci = Some(uci.to_string());
        rt.view.moves_uci.push(uci.to_string());
        rt.view.moves_san.push(san);
        rt.view.position = inspect_position(&rt.view.fen).map_err(|e| e.to_string())?;
        rt.view.draw_offer_from = None;
        rt.last_move_instant = Instant::now();

        let _ = rt.outbound_tx.send(WireMsg::Move {
            match_id: match_id.to_string(),
            ply: Some(current_ply),
            uci: uci.to_string(),
            white_ms: rt.view.white_ms,
            black_ms: rt.view.black_ms,
        });

        let finished_now = check_and_finalize_board_outcome(&mut rt.view);
        let snapshot = rt.view.clone();
        drop(guard);

        let final_view = if finished_now {
            self.persist_finished_match(snapshot).await
        } else {
            snapshot
        };
        let _ = self.events_tx.send(P2pUiEvent::MatchUpdate {
            match_view: final_view.clone(),
        });
        Ok(final_view)
    }

    pub async fn send_chat(&self, match_id: &str, text: &str) -> Result<ChatMessage, String> {
        let clean = text.trim();
        if clean.is_empty() {
            return Err("Message cannot be empty".to_string());
        }
        let mut guard = self.active_match.lock().await;
        let rt = guard
            .as_mut()
            .ok_or_else(|| "No active P2P match".to_string())?;
        if rt.view.match_id != match_id {
            return Err("Match ID mismatch".to_string());
        }
        let msg = ChatMessage {
            sender: rt.view.local_name.clone(),
            text: clean.to_string(),
            timestamp: chrono::Utc::now().format("%H:%M").to_string(),
        };
        rt.view.chat.push(msg.clone());
        let _ = rt.outbound_tx.send(WireMsg::Chat {
            match_id: match_id.to_string(),
            sender: msg.sender.clone(),
            text: msg.text.clone(),
        });
        let _ = self.events_tx.send(P2pUiEvent::ChatMessage {
            match_id: match_id.to_string(),
            message: msg.clone(),
        });
        Ok(msg)
    }

    pub async fn perform_match_action(
        &self,
        match_id: &str,
        action: &str,
    ) -> Result<LiveMatchView, String> {
        let mut guard = self.active_match.lock().await;
        let rt = guard
            .as_mut()
            .ok_or_else(|| "No active P2P match".to_string())?;
        if rt.view.match_id != match_id {
            return Err("Match ID mismatch".to_string());
        }

        let mut finished_now = false;
        match action {
            "resign" => {
                if rt.view.status == "active" {
                    rt.view.status = "finished".to_string();
                    rt.view.result = if rt.view.local_color == "white" {
                        "0-1".to_string()
                    } else {
                        "1-0".to_string()
                    };
                    rt.view.result_reason = Some(format!("{} resigned", rt.view.local_name));
                    let _ = rt.outbound_tx.send(WireMsg::Resign {
                        match_id: match_id.to_string(),
                    });
                    finished_now = true;
                }
            }
            "offer_draw" => {
                if rt.view.status == "active" {
                    rt.view.draw_offer_from = Some("local".to_string());
                    let _ = rt.outbound_tx.send(WireMsg::DrawOffer {
                        match_id: match_id.to_string(),
                    });
                }
            }
            "accept_draw" => {
                if rt.view.status == "active" && rt.view.draw_offer_from.as_deref() == Some("peer")
                {
                    rt.view.status = "finished".to_string();
                    rt.view.result = "1/2-1/2".to_string();
                    rt.view.result_reason = Some("Draw by mutual agreement".to_string());
                    rt.view.draw_offer_from = None;
                    let _ = rt.outbound_tx.send(WireMsg::DrawAccept {
                        match_id: match_id.to_string(),
                    });
                    finished_now = true;
                }
            }
            "decline_draw" => {
                rt.view.draw_offer_from = None;
                let _ = rt.outbound_tx.send(WireMsg::DrawDecline {
                    match_id: match_id.to_string(),
                });
            }
            "offer_rematch" => {
                rt.view.rematch_offer_from = Some("local".to_string());
                let _ = rt.outbound_tx.send(WireMsg::RematchOffer {
                    match_id: match_id.to_string(),
                });
            }
            "accept_rematch" => {
                let new_mid = Uuid::new_v4().to_string();
                let _ = rt.outbound_tx.send(WireMsg::RematchAccept {
                    match_id: match_id.to_string(),
                    new_match_id: new_mid.clone(),
                });
                reset_match_for_rematch(rt, new_mid);
            }
            _ => return Err(format!("Unknown match action '{}'", action)),
        }

        let snapshot = rt.view.clone();
        drop(guard);

        let final_view = if finished_now {
            self.persist_finished_match(snapshot).await
        } else {
            snapshot
        };
        let _ = self.events_tx.send(P2pUiEvent::MatchUpdate {
            match_view: final_view.clone(),
        });
        Ok(final_view)
    }

    async fn accept_loop(self) {
        while let Some(incoming) = self.endpoint.accept().await {
            let mgr = self.clone();
            tokio::spawn(async move {
                match incoming.await {
                    Ok(conn) => {
                        if let Err(e) = mgr.handle_incoming_connection(conn).await {
                            warn!("Incoming P2P connection error: {e}");
                        }
                    }
                    Err(e) => warn!("Failed accepting Iroh connection: {e}"),
                }
            });
        }
    }

    async fn handle_incoming_connection(&self, conn: iroh::endpoint::Connection) -> Result<(), String> {
        let peer_ep = conn.remote_id().to_string();
        let (mut send, mut recv) = conn
            .accept_bi()
            .await
            .map_err(|e| format!("accept_bi failed: {e}"))?;

        let first = read_wire_msg(&mut recv).await?;
        let (hosting_open, current_token, local_name) = {
            let id = self.identity.read().await;
            (id.hosting_open, id.invite_token.clone(), id.display_name.clone())
        };

        match first {
            WireMsg::Ping { token } => {
                let authorized = token == current_token;
                write_wire_msg(
                    &mut send,
                    &WireMsg::Pong {
                        display_name: local_name,
                        hosting_open,
                        endpoint_id: self.endpoint.id().to_string(),
                        authorized,
                    },
                )
                .await?;
                let _ = send.finish();
                tokio::time::sleep(Duration::from_millis(100)).await;
                Ok(())
            }
            WireMsg::Challenge {
                match_id,
                token,
                challenger_name,
                challenger_color,
                time_control_secs,
                increment_secs,
            } => {
                if token != current_token {
                    write_wire_msg(
                        &mut send,
                        &WireMsg::ChallengeDeclined {
                            match_id,
                            reason: "Invite token was revoked. Ask your friend for their new invite address.".into(),
                        },
                    )
                    .await?;
                    let _ = send.finish();
                    return Ok(());
                }
                if !hosting_open {
                    write_wire_msg(
                        &mut send,
                        &WireMsg::ChallengeDeclined {
                            match_id,
                            reason: "Host's board is currently closed to new games.".into(),
                        },
                    )
                    .await?;
                    let _ = send.finish();
                    return Ok(());
                }

                let host_color = if challenger_color == "white" {
                    "black"
                } else {
                    "white"
                }
                .to_string();

                let view = IncomingChallengeView {
                    match_id: match_id.clone(),
                    challenger_name: challenger_name.clone(),
                    challenger_endpoint_id: peer_ep.clone(),
                    host_color: host_color.clone(),
                    time_control_secs,
                    increment_secs,
                };

                let (tx, rx) = oneshot::channel();
                self.pending_incoming.lock().await.insert(
                    match_id.clone(),
                    PendingChallengeEntry {
                        view: view.clone(),
                        responder: tx,
                    },
                );
                let _ = self
                    .events_tx
                    .send(P2pUiEvent::IncomingChallenge { challenge: view });

                // Liveness & deadlock-freedom: wake immediately if challenger disconnects,
                // host responds, or 85s timeout expires!
                let accepted = tokio::select! {
                    res = rx => res.unwrap_or(false),
                    _ = conn.closed() => false,
                    _ = tokio::time::sleep(Duration::from_secs(85)) => false,
                };

                self.pending_incoming.lock().await.remove(&match_id);

                if !accepted {
                    write_wire_msg(
                        &mut send,
                        &WireMsg::ChallengeDeclined {
                            match_id: match_id.clone(),
                            reason: format!("{} declined the challenge.", local_name),
                        },
                    )
                    .await?;
                    let _ = send.finish();
                    let _ = self.events_tx.send(P2pUiEvent::ChallengeCleared {
                        match_id,
                        reason: "Declined".into(),
                    });
                    return Ok(());
                }

                write_wire_msg(
                    &mut send,
                    &WireMsg::ChallengeAccepted {
                        match_id: match_id.clone(),
                        host_name: local_name.clone(),
                    },
                )
                .await?;

                self.start_live_match(
                    conn,
                    send,
                    recv,
                    match_id,
                    peer_ep,
                    challenger_name,
                    local_name,
                    host_color,
                    time_control_secs,
                    increment_secs,
                )
                .await;
                Ok(())
            }
            _ => Ok(()),
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn start_live_match(
        &self,
        _conn: iroh::endpoint::Connection,
        mut send: SendStream,
        mut recv: RecvStream,
        match_id: String,
        peer_endpoint_id: String,
        peer_name: String,
        local_name: String,
        local_color: String,
        time_control_secs: u64,
        increment_secs: u64,
    ) {
        let initial_fen = position_to_fen(&Chess::default());
        let position = inspect_position(&initial_fen).expect("standard start fen");
        let (white_name, black_name) = if local_color == "white" {
            (local_name.clone(), peer_name.clone())
        } else {
            (peer_name.clone(), local_name.clone())
        };
        let init_ms = time_control_secs * 1000;

        let view = LiveMatchView {
            match_id: match_id.clone(),
            peer_name: peer_name.clone(),
            peer_endpoint_id: peer_endpoint_id.clone(),
            local_name: local_name.clone(),
            local_color: local_color.clone(),
            white_name,
            black_name,
            time_control_secs,
            increment_secs,
            white_ms: init_ms,
            black_ms: init_ms,
            status: "active".to_string(),
            result: "*".to_string(),
            result_reason: None,
            draw_offer_from: None,
            rematch_offer_from: None,
            fen: initial_fen,
            last_move_uci: None,
            moves_uci: Vec::new(),
            moves_san: Vec::new(),
            chat: vec![ChatMessage {
                sender: "System".into(),
                text: format!(
                    "Encrypted P2P board connected with {} via Iroh QUIC.",
                    peer_name
                ),
                timestamp: chrono::Utc::now().format("%H:%M").to_string(),
            }],
            position,
            saved_game_id: None,
        };

        let (outbound_tx, mut outbound_rx) = mpsc::unbounded_channel::<WireMsg>();

        {
            let mut guard = self.active_match.lock().await;
            *guard = Some(ActiveMatchRuntime {
                view: view.clone(),
                last_move_instant: Instant::now(),
                outbound_tx,
            });
        }

        let _ = self.events_tx.send(P2pUiEvent::MatchUpdate {
            match_view: view.clone(),
        });

        // Writer task
        let writer = tokio::spawn(async move {
            while let Some(msg) = outbound_rx.recv().await {
                if write_wire_msg(&mut send, &msg).await.is_err() {
                    break;
                }
            }
            let _ = send.finish();
        });

        // Reader loop
        loop {
            match read_wire_msg(&mut recv).await {
                Ok(msg) => {
                    self.handle_peer_match_msg(msg).await;
                }
                Err(_) => {
                    // Peer disconnected
                    let mut guard = self.active_match.lock().await;
                    if let Some(rt) = guard.as_mut() {
                        if rt.view.status == "active" {
                            rt.view.status = "disconnected".to_string();
                            rt.view.result_reason = Some("Friend disconnected".to_string());
                            let snap = rt.view.clone();
                            drop(guard);
                            let _ = self.events_tx.send(P2pUiEvent::MatchUpdate {
                                match_view: snap,
                            });
                        }
                    }
                    break;
                }
            }
        }

        writer.abort();
    }

    async fn handle_peer_match_msg(&self, msg: WireMsg) {
        let mut finished_snapshot: Option<LiveMatchView> = None;
        let mut update_snapshot: Option<LiveMatchView> = None;
        let mut chat_event: Option<(String, ChatMessage)> = None;

        {
            let mut guard = self.active_match.lock().await;
            let Some(rt) = guard.as_mut() else {
                return;
            };

            match msg {
                WireMsg::Move {
                    ply,
                    uci,
                    white_ms,
                    black_ms,
                    ..
                } => {
                    if rt.view.status != "active" {
                        return;
                    }
                    // Linearizability check: reject duplicate or out-of-order ply frames
                    if let Some(p) = ply {
                        if p != rt.view.moves_uci.len() {
                            warn!(
                                "Ignoring non-linearizable peer move {} at ply {} (current {})",
                                uci,
                                p,
                                rt.view.moves_uci.len()
                            );
                            return;
                        }
                    }
                    if rt.view.position.turn == rt.view.local_color {
                        warn!("Ignoring out-of-turn peer move {}", uci);
                        return;
                    }
                    if let Ok((next_pos, _, san)) = apply_uci_move(&rt.view.fen, &uci) {
                        rt.view.fen = position_to_fen(&next_pos);
                        rt.view.last_move_uci = Some(uci.clone());
                        rt.view.moves_uci.push(uci);
                        rt.view.moves_san.push(san);
                        rt.view.white_ms = white_ms;
                        rt.view.black_ms = black_ms;
                        rt.view.draw_offer_from = None;
                        if let Ok(st) = inspect_position(&rt.view.fen) {
                            rt.view.position = st;
                        }
                        rt.last_move_instant = Instant::now();
                        if check_and_finalize_board_outcome(&mut rt.view) {
                            finished_snapshot = Some(rt.view.clone());
                        } else {
                            update_snapshot = Some(rt.view.clone());
                        }
                    }
                }
                WireMsg::Chat {
                    match_id,
                    sender,
                    text,
                } => {
                    let cm = ChatMessage {
                        sender,
                        text,
                        timestamp: chrono::Utc::now().format("%H:%M").to_string(),
                    };
                    rt.view.chat.push(cm.clone());
                    chat_event = Some((match_id, cm));
                }
                WireMsg::DrawOffer { .. } => {
                    rt.view.draw_offer_from = Some("peer".to_string());
                    update_snapshot = Some(rt.view.clone());
                }
                WireMsg::DrawAccept { .. } => {
                    if rt.view.status == "active" {
                        rt.view.status = "finished".to_string();
                        rt.view.result = "1/2-1/2".to_string();
                        rt.view.result_reason = Some("Draw by mutual agreement".to_string());
                        rt.view.draw_offer_from = None;
                        finished_snapshot = Some(rt.view.clone());
                    }
                }
                WireMsg::DrawDecline { .. } => {
                    rt.view.draw_offer_from = None;
                    update_snapshot = Some(rt.view.clone());
                }
                WireMsg::Resign { .. } => {
                    if rt.view.status == "active" {
                        rt.view.status = "finished".to_string();
                        rt.view.result = if rt.view.local_color == "white" {
                            "1-0".to_string()
                        } else {
                            "0-1".to_string()
                        };
                        rt.view.result_reason = Some(format!("{} resigned", rt.view.peer_name));
                        finished_snapshot = Some(rt.view.clone());
                    }
                }
                WireMsg::RematchOffer { .. } => {
                    rt.view.rematch_offer_from = Some("peer".to_string());
                    update_snapshot = Some(rt.view.clone());
                }
                WireMsg::RematchAccept { new_match_id, .. } => {
                    reset_match_for_rematch(rt, new_match_id);
                    update_snapshot = Some(rt.view.clone());
                }
                _ => {}
            }
        }

        if let Some((mid, cm)) = chat_event {
            let _ = self.events_tx.send(P2pUiEvent::ChatMessage {
                match_id: mid,
                message: cm,
            });
        }
        if let Some(snap) = finished_snapshot {
            let saved = self.persist_finished_match(snap).await;
            let _ = self.events_tx.send(P2pUiEvent::MatchUpdate {
                match_view: saved,
            });
        } else if let Some(snap) = update_snapshot {
            let _ = self.events_tx.send(P2pUiEvent::MatchUpdate {
                match_view: snap,
            });
        }
    }

    async fn persist_finished_match(&self, mut view: LiveMatchView) -> LiveMatchView {
        if view.moves_san.is_empty() || view.saved_game_id.is_some() {
            return view;
        }
        let pgn = build_pgn(
            &view.white_name,
            &view.black_name,
            &view.result,
            "P2P Friend Match",
            &view.moves_san,
        );
        let (opening_slug, opening_name, eco) = classify_opening(&view.moves_san, None, None);
        let gid = Uuid::new_v4().to_string();

        let res = sqlx::query(
            r#"INSERT INTO imported_games
               (id, source, external_id, white_name, black_name, player_color, result, opening_slug, opening_name, eco, pgn)
               VALUES (?, 'p2p', ?, ?, ?, ?, ?, ?, ?, ?, ?)"#,
        )
        .bind(&gid)
        .bind(&view.match_id)
        .bind(&view.white_name)
        .bind(&view.black_name)
        .bind(&view.local_color)
        .bind(&view.result)
        .bind(&opening_slug)
        .bind(&opening_name)
        .bind(&eco)
        .bind(&pgn)
        .execute(&self.pool)
        .await;

        if res.is_ok() {
            view.saved_game_id = Some(gid.clone());
            if let Some(rt) = self.active_match.lock().await.as_mut() {
                if rt.view.match_id == view.match_id {
                    rt.view.saved_game_id = Some(gid);
                }
            }
        }
        view
    }
}

fn reset_match_for_rematch(rt: &mut ActiveMatchRuntime, new_match_id: String) {
    let new_color = if rt.view.local_color == "white" {
        "black"
    } else {
        "white"
    }
    .to_string();
    let (white_name, black_name) = if new_color == "white" {
        (rt.view.local_name.clone(), rt.view.peer_name.clone())
    } else {
        (rt.view.peer_name.clone(), rt.view.local_name.clone())
    };
    let fen = position_to_fen(&Chess::default());
    rt.view.match_id = new_match_id;
    rt.view.local_color = new_color;
    rt.view.white_name = white_name;
    rt.view.black_name = black_name;
    rt.view.white_ms = rt.view.time_control_secs * 1000;
    rt.view.black_ms = rt.view.time_control_secs * 1000;
    rt.view.status = "active".to_string();
    rt.view.result = "*".to_string();
    rt.view.result_reason = None;
    rt.view.draw_offer_from = None;
    rt.view.rematch_offer_from = None;
    rt.view.fen = fen.clone();
    rt.view.last_move_uci = None;
    rt.view.moves_uci.clear();
    rt.view.moves_san.clear();
    rt.view.saved_game_id = None;
    rt.view.position = inspect_position(&fen).expect("start fen");
    rt.last_move_instant = Instant::now();
}

fn apply_elapsed_clock(view: &mut LiveMatchView, since: Instant) {
    if view.status != "active" || view.time_control_secs == 0 || view.moves_uci.is_empty() {
        return;
    }
    let elapsed = since.elapsed().as_millis() as u64;
    if view.position.turn == "white" {
        view.white_ms = view.white_ms.saturating_sub(elapsed);
    } else {
        view.black_ms = view.black_ms.saturating_sub(elapsed);
    }
}

fn check_and_finalize_board_outcome(view: &mut LiveMatchView) -> bool {
    if !view.position.is_game_over {
        return false;
    }
    view.status = "finished".to_string();
    view.result = view
        .position
        .outcome
        .clone()
        .unwrap_or_else(|| "1/2-1/2".to_string());
    view.result_reason = Some(if view.position.is_checkmate {
        "Checkmate".to_string()
    } else if view.position.is_stalemate {
        "Stalemate".to_string()
    } else if view.position.is_insufficient_material {
        "Insufficient material".to_string()
    } else {
        "Game over".to_string()
    });
    true
}

async fn write_wire_msg(send: &mut SendStream, msg: &WireMsg) -> Result<(), String> {
    let payload = serde_json::to_vec(msg).map_err(|e| format!("Serialize error: {e}"))?;
    let len = (payload.len() as u32).to_be_bytes();
    send.write_all(&len)
        .await
        .map_err(|e| format!("Write len failed: {e}"))?;
    send.write_all(&payload)
        .await
        .map_err(|e| format!("Write payload failed: {e}"))?;
    send.flush()
        .await
        .map_err(|e| format!("Flush failed: {e}"))?;
    Ok(())
}

async fn read_wire_msg(recv: &mut RecvStream) -> Result<WireMsg, String> {
    let mut len_buf = [0u8; 4];
    recv.read_exact(&mut len_buf)
        .await
        .map_err(|e| format!("Read len failed: {e}"))?;
    let len = u32::from_be_bytes(len_buf) as usize;
    if len > 256 * 1024 {
        return Err("Frame too large".to_string());
    }
    let mut buf = vec![0u8; len];
    recv.read_exact(&mut buf)
        .await
        .map_err(|e| format!("Read payload failed: {e}"))?;
    serde_json::from_slice(&buf).map_err(|e| format!("Deserialize error: {e}"))
}

async fn load_or_create_identity(
    pool: &SqlitePool,
    initial_display_name: Option<String>,
) -> Result<(SecretKey, String, bool, String), String> {
    if let Some(row) = sqlx::query(
        "SELECT secret_key_hex, invite_token, hosting_open, display_name FROM p2p_identity WHERE id = 1",
    )
    .fetch_optional(pool)
    .await
    .map_err(|e| e.to_string())?
    {
        let sk_hex: String = row.get("secret_key_hex");
        let token: String = row.get("invite_token");
        let hosting_open: i64 = row.get("hosting_open");
        let mut display_name: String = row.get("display_name");
        if let Some(override_name) = initial_display_name {
            if !override_name.trim().is_empty() {
                display_name = override_name;
                sqlx::query("UPDATE p2p_identity SET display_name = ? WHERE id = 1")
                    .bind(&display_name)
                    .execute(pool)
                    .await
                    .ok();
            }
        }
        let bytes = hex_decode_32(&sk_hex)?;
        return Ok((
            SecretKey::from_bytes(&bytes),
            token,
            hosting_open != 0,
            display_name,
        ));
    }

    let sk = SecretKey::generate();
    let sk_hex = hex_encode(&sk.to_bytes());
    let token = random_hex_token(12);
    let display_name = initial_display_name
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Player".to_string());

    sqlx::query(
        "INSERT INTO p2p_identity (id, secret_key_hex, invite_token, hosting_open, display_name) VALUES (1, ?, ?, 1, ?)",
    )
    .bind(&sk_hex)
    .bind(&token)
    .bind(&display_name)
    .execute(pool)
    .await
    .map_err(|e| e.to_string())?;

    sqlx::query("UPDATE user_profile SET display_name = ? WHERE id = 1")
        .bind(&display_name)
        .execute(pool)
        .await
        .ok();

    Ok((sk, token, true, display_name))
}

fn random_hex_token(bytes_len: usize) -> String {
    let mut rng = rand::thread_rng();
    let mut b = vec![0u8; bytes_len];
    rng.fill(&mut b[..]);
    hex_encode(&b)
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

fn hex_decode_32(s: &str) -> Result<[u8; 32], String> {
    if s.len() != 64 {
        return Err("Invalid secret key length".to_string());
    }
    let mut out = [0u8; 32];
    for i in 0..32 {
        out[i] = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16)
            .map_err(|e| format!("Invalid hex in secret key: {e}"))?;
    }
    Ok(out)
}
