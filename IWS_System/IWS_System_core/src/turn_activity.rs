use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use iws_agent_core::control_loop::{TurnControl, TurnObserver};
use iws_ipp_runtime::ports::ObjectFault;
use iws_llm::turns::ToolCall;
use iws_ui_connection::{PermissionMode, UiApplicationError};
use serde_json::{Value, json};
use tokio::sync::oneshot;
use uuid::Uuid;

#[derive(Default)]
pub(crate) struct TurnActivities(Mutex<BTreeMap<String, Arc<TurnActivity>>>);

pub(crate) struct ActiveTurn(pub Arc<TurnActivity>);

impl Drop for ActiveTurn {
    fn drop(&mut self) {
        let mut state = self.0.state.lock().expect("turn activity lock");
        state.active = false;
        state.approval = None;
        for event in &mut state.events {
            if event["status"] == "running" {
                event["status"] = json!("interrupted");
            }
        }
    }
}

impl TurnActivities {
    pub fn begin(
        &self,
        session: &str,
        mode: PermissionMode,
        id: Uuid,
        max_tool_calls: u32, //DeepSeek-V4-flash
        max_rounds: u32,     //DeepSeek-V4-flash
    ) -> Result<ActiveTurn, UiApplicationError> {
        self.begin_with_tool_policy(session, mode, id, max_tool_calls, max_rounds, true)
    }

    pub fn begin_with_tool_policy(
        &self,
        session: &str,
        mode: PermissionMode,
        id: Uuid,
        max_tool_calls: u32,
        max_rounds: u32,
        allow_tool_calls: bool,
    ) -> Result<ActiveTurn, UiApplicationError> {
        //DeepSeek-V4-flash
        let mut turns = self.0.lock().expect("turn registry lock");
        if turns.get(session).is_some_and(|turn| turn.active()) {
            return Err(UiApplicationError::Unavailable);
        }
        if !turns.contains_key(session) && turns.len() >= 32 {
            let oldest = turns
                .iter()
                .filter(|(_, turn)| !turn.active())
                .min_by_key(|(_, turn)| turn.started_at)
                .map(|(session, _)| session.clone());
            turns.remove(&oldest.ok_or(UiApplicationError::Unavailable)?);
        }
        let turn = Arc::new(TurnActivity {
            id,
            control: TurnControl::default(),
            max_tool_calls, //DeepSeek-V4-flash
            max_rounds,     //DeepSeek-V4-flash
            mode,           //DeepSeek-V4-flash
            allow_tool_calls,
            started_at: Instant::now(),
            state: Mutex::new(ActivityState {
                active: true,
                approval: None,
                events: VecDeque::new(),
                rounds: 0,
                tool_calls: 0,
                notes: VecDeque::new(),
            }),
        });
        turns.insert(session.to_owned(), turn.clone());
        Ok(ActiveTurn(turn))
    }

    pub fn cancel(&self, session: &str, id: Uuid) -> Result<(), UiApplicationError> {
        let turn = self.get(session).ok_or(UiApplicationError::NotFound)?; // iws-system resolve the targeted turn before locking its state 2026-12-03-12-18
        let mut state = turn.state.lock().expect("turn activity lock"); // iws-system serialize Stop with approval decisions 2026-12-03-12-18
        if turn.id != id || !state.active { // iws-system reject a foreign or ended turn 2026-12-03-12-18
            return Err(UiApplicationError::NotFound); // iws-system preserve the public missing-turn result 2026-12-03-12-18
        } // iws-system close the turn-identity guard 2026-12-03-12-18
        turn.control.cancel(); // iws-system publish Stop while decision admission is excluded 2026-12-03-12-18
        state.approval = None; // iws-system revoke the pending approval atomically with Stop 2026-12-03-12-18
        Ok(())
    }

    fn get(&self, session: &str) -> Option<Arc<TurnActivity>> {
        self.0
            .lock()
            .expect("turn registry lock")
            .get(session)
            .cloned()
    }

    pub fn snapshot(&self, session: &str) -> Value {
        let Some(turn) = self.get(session) else {
            return json!({"active": false, "approval": null, "events": []});
        };
        let state = turn.state.lock().expect("turn activity lock");
        json!({"active": state.active, "turn_id": turn.id.to_string(), "events": state.events,
            "model_round": state.rounds, "max_tool_calls": turn.max_tool_calls, "tool_calls": state.tool_calls,
            "max_rounds": turn.max_rounds, //DeepSeek-V4-flash
            "notes": state.notes, //DeepSeek-V4-flash
            "approval": state.approval.as_ref().map(|approval| &approval.info)})
    }

    /// Bounded, persisted snapshot of the turn for post-run inspection. Mirrors //DeepSeek-V4-flash
    /// the live activity shape so the UI can render it the same way. //DeepSeek-V4-flash
    pub fn diagnostics(&self, session: &str, id: Uuid) -> Value {
        //DeepSeek-V4-flash
        let Some(turn) = self.get(session).filter(|turn| turn.id == id) else {
            //DeepSeek-V4-flash
            return json!({"model_round": 0, "tool_calls": 0, "notes": [], "events": []}); //DeepSeek-V4-flash
        }; //DeepSeek-V4-flash
        let state = turn.state.lock().expect("turn activity lock"); //DeepSeek-V4-flash
        json!({ //DeepSeek-V4-flash
            "turn_id": turn.id.to_string(), //DeepSeek-V4-flash
            "model_round": state.rounds, //DeepSeek-V4-flash
            "max_rounds": turn.max_rounds, //DeepSeek-V4-flash
            "tool_calls": state.tool_calls, //DeepSeek-V4-flash
            "max_tool_calls": turn.max_tool_calls, //DeepSeek-V4-flash
            "notes": state.notes, //DeepSeek-V4-flash
            "events": state.events, //DeepSeek-V4-flash
        }) //DeepSeek-V4-flash
    } //DeepSeek-V4-flash

    pub fn decide( // iws-system require turn-bound one-use approval 2026-12-03-16-01
        &self, // iws-system bind approval decisions to their active turn 2026-12-03-15-58
        session: &str, // iws-system retain session lookup for the pending action 2026-12-03-15-58
        turn_id: Uuid, // iws-system require the owning turn identity 2026-12-03-15-58
        approval_id: Uuid, // iws-system require the expected one-use action 2026-12-03-15-58
        allow: bool, // iws-system preserve the explicit approval decision 2026-12-03-15-58
    ) -> Result<(), UiApplicationError> { // iws-system preserve the existing public result 2026-12-03-15-58
        let turn = self.get(session).ok_or(UiApplicationError::NotFound)?;
        let mut state = turn.state.lock().expect("turn activity lock");
        let approval_matches = state // iws-system compare the expected action under the turn lock 2026-12-03-15-58
            .approval // iws-system inspect only the current pending decision 2026-12-03-15-58
            .as_ref() // iws-system borrow approval state without consuming it 2026-12-03-15-58
            .is_some_and(|approval| approval.id == approval_id); // iws-system keep stale decisions from matching 2026-12-03-15-58
        if turn.id != turn_id || !state.active || !approval_matches { // iws-system reject wrong-turn and ended-turn decisions 2026-12-03-15-58
            return Err(UiApplicationError::NotFound);
        }
        state
            .approval
            .take()
            .expect("matched approval")
            .decision
            .send(allow)
            .map_err(|_| UiApplicationError::NotFound)
    }
}

struct Approval {
    id: Uuid,
    info: Value,
    decision: oneshot::Sender<bool>,
}

struct ActivityState {
    active: bool,
    approval: Option<Approval>,
    events: VecDeque<Value>,
    rounds: u32,
    tool_calls: u32,
    notes: VecDeque<Value>,
}

pub(crate) struct TurnActivity {
    id: Uuid,
    pub control: TurnControl,
    max_tool_calls: u32,  //DeepSeek-V4-flash
    max_rounds: u32,      //DeepSeek-V4-flash
    mode: PermissionMode, //DeepSeek-V4-flash
    allow_tool_calls: bool,
    started_at: Instant,
    state: Mutex<ActivityState>,
}

impl TurnActivity {
    fn active(&self) -> bool {
        self.state.lock().expect("turn activity lock").active
    }

    fn add_event(&self, call: &ToolCall, status: &str) {
        let mut state = self.state.lock().expect("turn activity lock");
        if state.events.len() == 12 {
            state.events.pop_front();
        }
        state.events.push_back(
            json!({"id": call.call_id, "tool": call.tool_id, "status": status,
            "input": capability_input(call)}),
        );
    }
}

fn capability_input(call: &ToolCall) -> Option<&str> {
    match call.tool_id.as_str() {
        "arsenal_ocr" => call.arguments["filename"].as_str(),
        "spear_catalog" => call.arguments["catalog"].as_str(),
        _ => None,
    }
}

#[async_trait::async_trait]
impl TurnObserver for TurnActivity {
    fn max_tool_calls(&self) -> Option<u32> {
        Some(self.max_tool_calls)
    }

    fn max_model_rounds(&self) -> Option<u32> {
        //DeepSeek-V4-flash
        Some(self.max_rounds) //DeepSeek-V4-flash
    } //DeepSeek-V4-flash

    fn model_round(&self, round: u32) {
        self.state.lock().expect("turn activity lock").rounds = round;
    }

    fn model_note(&self, round: u32, content: &str) {
        if content.trim().is_empty() {
            return;
        }
        let mut state = self.state.lock().expect("turn activity lock");
        if state.notes.len() == 12 {
            state.notes.pop_front();
        }
        state.notes.push_back(
            json!({"round": round, "text": content.trim().chars().take(512).collect::<String>()}),
        );
    }

    async fn authorize(
        &self,
        call: &ToolCall,
        authority: &str,
        read_only: bool,
    ) -> Result<(), ObjectFault> {
        if !self.allow_tool_calls {
            self.add_event(call, "denied");
            return Err(ObjectFault {
                code: "AGENT_PLAN_ONLY".to_owned(),
            });
        }
        if matches!(self.mode, PermissionMode::AllowAll)
            || matches!(self.mode, PermissionMode::Assisted) && read_only
        {
            return Ok(());
        }
        let id = Uuid::new_v4(); // iws-system create a one-use approval handle 2026-12-03-12-18
        let (decision, pending) = oneshot::channel(); // iws-system create the local decision channel 2026-12-03-12-18
        { // iws-system bound the approval-state lock to admission only 2026-12-03-12-18
            let mut state = self.state.lock().expect("turn activity lock"); // iws-system serialize approval admission with Stop 2026-12-03-12-18
            if !state.active || self.control.cancellation_requested() { // iws-system refuse approval for an ended or stopped turn 2026-12-03-12-18
                return Err(ObjectFault { // iws-system return the existing cancellation fault 2026-12-03-12-18
                    code: "AGENT_CANCELLED".to_owned(), // iws-system distinguish Stop from ordinary denial 2026-12-03-12-18
                }); // iws-system close the cancellation fault 2026-12-03-12-18
            } // iws-system close the live-turn approval guard 2026-12-03-12-18
            state.approval = Some(Approval { // iws-system publish approval while holding the turn lock 2026-12-03-12-18
                id, // iws-system bind the pending decision to its one-use ID 2026-12-03-12-18
                info: json!({"id": id.to_string(), "tool": call.tool_id, "authority": authority, // iws-system include action identity in bounded approval metadata 2026-12-03-12-20
                    "input": capability_input(call), "arguments": call.arguments}), // iws-system retain the exact proposal metadata 2026-12-03-12-18
                decision, // iws-system install the live decision sender 2026-12-03-12-18
            }); // iws-system finish publishing the pending approval 2026-12-03-12-18
        } // iws-system release turn state before awaiting a decision 2026-12-03-12-18
        if pending.await == Ok(true) {
            Ok(())
        } else {
            self.add_event(call, "denied");
            Err(ObjectFault {
                code: "AGENT_TOOL_NOT_AUTHORIZED".to_owned(),
            })
        }
    }

    fn started(&self, call: &ToolCall) {
        self.state.lock().expect("turn activity lock").tool_calls += 1;
        self.add_event(call, "running");
    }

    fn finished(&self, call_id: &str, tool_id: &str, result: &Value, failed: bool) {
        let mut state = self.state.lock().expect("turn activity lock");
        if let Some(event) = state
            .events
            .iter_mut()
            .rev()
            .find(|event| event["id"] == call_id)
        {
            event["status"] = json!(if failed { "failed" } else { "completed" });
            if matches!(tool_id, "arsenal_ocr" | "spear_catalog") {
                event["result"] = result.clone();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn assisted_allows_arsenal_read_and_awaits_a_matching_write_decision() {
        let activities = TurnActivities::default();
        let turn_id = Uuid::from_u128(1); // iws-system use a stable expected turn identity 2026-12-03-15-58
        let turn = activities
            .begin("first", PermissionMode::Assisted, turn_id, 16, 50) // iws-system bind the approval to this run 2026-12-03-15-58
            .unwrap();
        let ocr = ToolCall {
            call_id: "read".into(),
            tool_id: "arsenal_ocr".into(),
            arguments: json!({"filename": "scan.png"}),
        };
        turn.0
            .authorize(&ocr, "workspace_read", true)
            .await
            .unwrap();
        assert!(activities.snapshot("first")["approval"].is_null());

        let write = ToolCall {
            call_id: "write".into(),
            tool_id: "create_file".into(),
            arguments: json!({"path": "note.txt", "content": "approved"}),
        };
        let approval = turn.0.authorize(&write, "workspace_write", false);
        tokio::pin!(approval);
        assert!(
            std::future::poll_fn(|context| std::task::Poll::Ready(
                approval.as_mut().poll(context).is_pending()
            ))
            .await
        );
        let snapshot = activities.snapshot("first");
        assert_eq!(snapshot["approval"]["tool"], write.tool_id);
        assert_eq!(snapshot["approval"]["arguments"], write.arguments);
        let id = Uuid::parse_str(snapshot["approval"]["id"].as_str().unwrap()).unwrap();
        assert!(activities.decide("other", turn_id, id, true).is_err()); // iws-system reject decisions from another session 2026-12-03-15-58
        let wrong_turn_id = Uuid::from_u128(2); // iws-system exercise a foreign turn in the owning session 2026-12-03-15-58
        assert!(activities.decide("first", wrong_turn_id, id, true).is_err()); // iws-system reject a wrong-turn decision 2026-12-03-15-58
        assert_eq!( // iws-system preserve the approval after a rejected decision 2026-12-03-16-01
            activities.snapshot("first")["approval"]["id"], // iws-system inspect the still-pending action 2026-12-03-16-01
            json!(id.to_string()) // iws-system compare its exact one-use ID 2026-12-03-16-01
        ); // iws-system finish the non-consuming decision assertion 2026-12-03-16-01
        activities.decide("first", turn_id, id, true).unwrap(); // iws-system accept only the matching turn and action 2026-12-03-15-58
        approval.await.unwrap();
        assert!(activities.decide("first", turn_id, id, true).is_err()); // iws-system keep an accepted decision one-use 2026-12-03-15-58
        assert!(activities.snapshot("first")["approval"].is_null());
    }

    #[tokio::test]
    async fn manual_decision_is_single_use_and_bound_to_its_session() {
        let activities = TurnActivities::default();
        let turn_id = Uuid::new_v4(); // iws-system retain the manual turn identity for decisions 2026-12-03-15-58
        let turn = activities
            .begin("first", PermissionMode::Manual, turn_id, 16, 50) // iws-system bind the manual approval to its turn 2026-12-03-15-58
            .unwrap();
        let call = ToolCall {
            call_id: "call-1".into(),
            tool_id: "spear_catalog".into(),
            arguments: json!({"catalog": "global"}),
        };
        let approval = turn.0.authorize(&call, "workspace_read", true);
        tokio::pin!(approval);
        assert!(
            std::future::poll_fn(|context| std::task::Poll::Ready(
                approval.as_mut().poll(context).is_pending()
            ))
            .await
        );
        let snapshot = activities.snapshot("first");
        let id = Uuid::parse_str(snapshot["approval"]["id"].as_str().unwrap()).unwrap();
        assert!(activities.decide("other", turn_id, id, true).is_err()); // iws-system reject a foreign session decision 2026-12-03-15-58
        activities.decide("first", turn_id, id, false).unwrap(); // iws-system bind denial to the owning turn and action 2026-12-03-15-58
        assert!(activities.decide("first", turn_id, id, true).is_err()); // iws-system keep denied decisions one-use 2026-12-03-15-58
        assert!(approval.await.is_err());
        assert_eq!(
            activities.snapshot("first")["events"][0]["status"],
            "denied"
        );
    }

    #[tokio::test] // iws-system reject a decision after stop 2026-12-03-12-18
    async fn cancellation_rejects_late_approval() { // iws-system cover pending approval settlement 2026-12-03-12-18
        let activities = TurnActivities::default(); // iws-system create the per-session turn registry 2026-12-03-12-18
        let turn_id = Uuid::new_v4(); // iws-system bind cancellation to the owning turn 2026-12-03-12-18
        let turn = activities // iws-system create the approval-owning run 2026-12-03-12-18
            .begin("first", PermissionMode::Manual, turn_id, 16, 50) // iws-system start one bounded manual turn 2026-12-03-12-18
            .unwrap(); // iws-system require turn admission 2026-12-03-12-18
        let call = ToolCall { // iws-system describe the proposal awaiting approval 2026-12-03-12-18
            call_id: "stoppable".to_owned(), // iws-system bind the pending action identity 2026-12-03-12-18
            tool_id: "create_file".to_owned(), // iws-system select an action requiring approval 2026-12-03-12-18
            arguments: json!({"path": "note.txt", "content": "approved"}), // iws-system keep the fixture local and bounded 2026-12-03-12-18
        }; // iws-system finish the proposal fixture 2026-12-03-12-18
        let approval = turn.0.authorize(&call, "workspace_write", false); // iws-system begin the live approval wait 2026-12-03-12-18
        tokio::pin!(approval); // iws-system keep the approval future pending for the race 2026-12-03-12-18
        assert!( // iws-system require approval to be pending before Stop 2026-12-03-12-18
            std::future::poll_fn(|context| std::task::Poll::Ready( // iws-system poll once without waiting for human input 2026-12-03-12-18
                approval.as_mut().poll(context).is_pending() // iws-system verify the pending proposal has not been decided 2026-12-03-12-18
            )) // iws-system finish the pending-state poll 2026-12-03-12-18
            .await // iws-system complete the deterministic poll 2026-12-03-12-18
        ); // iws-system assert the approval wait is live 2026-12-03-12-18
        let snapshot = activities.snapshot("first"); // iws-system read the exact active approval handle 2026-12-03-12-18
        let approval_id = Uuid::parse_str(snapshot["approval"]["id"].as_str().unwrap()).unwrap(); // iws-system retain its opaque one-use ID 2026-12-03-12-18
        activities.cancel("first", turn_id).unwrap(); // iws-system accept Stop for the owning turn 2026-12-03-12-18
        assert!( // iws-system reject approval after accepted Stop 2026-12-03-16-01
            activities // iws-system attempt settlement against the stopped turn 2026-12-03-16-01
                .decide("first", turn_id, approval_id, true) // iws-system supply its stale action identity 2026-12-03-16-01
                .is_err() // iws-system require the stale decision to fail 2026-12-03-16-01
        ); // iws-system finish the post-Stop assertion 2026-12-03-16-01
        assert!(activities.snapshot("first")["approval"].is_null()); // iws-system remove stale approval from the live view 2026-12-03-12-18
        let late_authorization = tokio::time::timeout( // iws-system bound a new authorization attempt after Stop 2026-12-03-12-18
            std::time::Duration::from_secs(1), // iws-system prevent an unbounded approval-wait regression 2026-12-03-12-18
            turn.0.authorize(&call, "workspace_write", false), // iws-system retry the same action after cancellation 2026-12-03-12-18
        ) // iws-system finish the bounded authorization attempt 2026-12-03-12-18
        .await // iws-system wait for the immediate cancellation result 2026-12-03-12-18
        .expect("stopped turns must not create another approval") // iws-system reject a new pending authorization wait 2026-12-03-12-18
        .expect_err("a stopped turn cannot authorize another action"); // iws-system require cancellation rather than approval 2026-12-03-12-18
        assert_eq!(late_authorization.code, "AGENT_CANCELLED"); // iws-system preserve the typed stop outcome 2026-12-03-12-18
        assert!(activities.snapshot("first")["approval"].is_null()); // iws-system ensure no late approval is published 2026-12-03-12-18
        assert!(approval.await.is_err()); // iws-system ensure cancellation closes the pending decision channel 2026-12-03-12-18
    } // iws-system finish the late-approval regression 2026-12-03-12-18
}
