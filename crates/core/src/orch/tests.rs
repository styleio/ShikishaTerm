//! The commands, played through with made-up tabs: a lead, its workers, and
//! the ways a chain of work goes wrong.

use super::*;
use std::sync::mpsc::{Receiver, channel};

/// Who the made-up tab called `id` is
fn uid(id: &str) -> String {
    format!("uid-{id}")
}

fn tab(id: &str, state: TabState) -> TabFact {
    TabFact {
        id: id.to_string(),
        uid: uid(id),
        called: format!("called-{id}"),
        title: id.to_string(),
        ai: true,
        cli: if id.starts_with("codex") { "codex".into() } else { "claude".into() },
        state,
        folder: Some("/work/repo".into()),
        far: false,
        reachable: true,
        bridge: false,
        incarnation: Some(1),
        typed_request: id.starts_with("claude"),
        failure: None,
        refused: false,
        being_typed_in: false,
        here: true,
    }
}

struct World {
    o: Orchestra,
    scene: Scene,
    named: HashSet<String>,
    limits: Limits,
}

impl World {
    fn new() -> Self {
        Self {
            o: Orchestra::in_memory(),
            scene: Scene {
                tabs: vec![tab("lead", TabState::Busy), tab("claude", TabState::Done), tab("codex", TabState::Done)],
            },
            named: ["claude", "codex"].iter().map(|s| s.to_string()).collect(),
            limits: Limits { max_assignments: 40, max_depth: 1 },
        }
    }

    fn set(&mut self, id: &str, state: TabState) {
        self.scene.tabs.iter_mut().find(|t| t.id == id).unwrap().state = state;
    }

    /// A call from `from`, and its answer if it came at once
    fn send(&mut self, from: &str, method: &str, params: Vec<Value>) -> (Receiver<Result<Value, String>>, Vec<Effect>) {
        let (tx, rx) = channel();
        // Named by who each is, as the loop settles them
        let named: HashSet<String> = self.named.iter().map(|n| uid(n)).collect();
        let fx = self.o.call(
            Call {
                caller: Some(format!("called-{from}")),
                incarnation: Some(1),
                method: method.into(),
                params,
                reply: tx,
            },
            &self.scene,
            &named,
            self.limits,
        );
        (rx, fx)
    }

    fn ok(&mut self, from: &str, method: &str, params: Vec<Value>) -> Value {
        let (rx, _) = self.send(from, method, params);
        rx.try_recv().expect("answered at once").unwrap_or_else(|e| panic!("{method}: {e}"))
    }

    fn err(&mut self, from: &str, method: &str, params: Vec<Value>) -> String {
        let (rx, _) = self.send(from, method, params);
        rx.try_recv().expect("answered at once").expect_err("refused")
    }

    /// Dispatch and play the tab starting on it
    fn assign(&mut self, task: &str, to: &str) -> Value {
        let (rx, _) = self.send("lead", "assign", vec![json!(task), json!(to)]);
        assert!(rx.try_recv().is_err(), "held until the tab has taken it");
        let fx = self.o.tick(&self.scene);
        assert!(
            fx.iter().any(|e| matches!(e, Effect::Type { tab, text, .. } if *tab == uid(to) && text.contains("--- t"))),
            "{fx:?}"
        );
        self.set(to, TabState::Busy);
        self.o.tick(&self.scene);
        rx.try_recv().unwrap().unwrap()
    }
}

#[test]
fn the_whole_loop_implement_review_fix_close() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("ship the parser fix")]);
    let t1 = w.ok("lead", "task_add", vec![json!("Implement the fix in parser.rs. Done when cargo test passes.")]);
    assert_eq!(t1["task"], "t1");
    let d = w.assign("t1", "claude");
    assert_eq!(d["assignment"], "a1");
    assert_eq!(d["next"][0], "shikisha inbox wait");

    // The lead waits; nothing yet
    let (rx, _) = w.send("lead", "inbox", vec![json!("wait")]);
    assert!(rx.try_recv().is_err());

    // The worker reports; the lead's wait is answered with it
    let r = w.ok("claude", "report", vec![json!("done"), json!("Fixed it."), json!("Tests pass."), json!("nothing")]);
    assert_eq!(r["state"], "reported");
    w.o.tick(&w.scene);
    let got = rx.try_recv().unwrap().unwrap();
    assert_eq!(got["mail"][0]["kind"], "report");
    let handover = got["handover"].as_i64().unwrap();

    // A second report is harmless
    assert_eq!(w.ok("claude", "report", vec![json!("done"), json!("again")])["state"], "already reported");

    // Review, then close
    w.ok("lead", "task_add", vec![json!("Review commit abc on branch fix."), json!({"deps": ["t1"]})]);
    w.ok("lead", "inbox", vec![json!({"dealt": handover})]);
    w.assign("t2", "codex");
    w.ok("codex", "report", vec![json!("done"), json!("Reviewed."), json!("No findings."), json!("nothing")]);

    // Loose ends: both tabs still undecided, inbox unread
    let e = w.err("lead", "job_close", vec![json!("done")]);
    assert!(e.contains("let_go a1") && e.contains("let_go a2") && e.contains("inbox"), "{e}");
    let b = w.ok("lead", "inbox", vec![]);
    w.ok("lead", "inbox", vec![json!({"dealt": b["handover"]})]);
    // Neither tab was opened by this job: released means kept, not closed
    let (rx, fx) = w.send("lead", "let_go", vec![json!("a1")]);
    assert_eq!(rx.try_recv().unwrap().unwrap()["closed"], false);
    assert!(fx.is_empty());
    w.ok("lead", "keep", vec![json!("a2")]);
    assert_eq!(w.ok("lead", "job_close", vec![json!("done")])["state"], "closed");
}

/// What the inbox does not understand is refused with what came, never passed
/// over: PowerShell took the quotes out of `'{"dealt":668}'`, the word was
/// passed over, and the mail came back for ever, hiding what came after it
#[test]
fn the_inbox_refuses_what_it_does_not_understand() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.assign("t1", "claude");
    w.ok("claude", "report", vec![json!("done"), json!("Did it."), json!("ok"), json!("nothing")]);
    let got = w.ok("lead", "inbox", vec![]);
    let h = got["handover"].as_i64().unwrap();
    // Told how to say it is dealt with in words no shell takes anything out of
    let next = got["next"].as_array().unwrap().last().unwrap().as_str().unwrap().to_string();
    assert!(next.starts_with(&format!("shikisha inbox wait --dealt {h} ")), "{next}");

    let e = w.err("lead", "inbox", vec![json!(format!("{{dealt:{h}}}"))]);
    assert!(e.contains(&format!("`{{dealt:{h}}}`")) && e.contains("--dealt <handover>"), "{e}");
    let e = w.err("lead", "inbox", vec![json!({"delt": h})]);
    assert!(e.contains("no option `delt`") && e.contains("dealt"), "{e}");
    let e = w.err("lead", "inbox", vec![json!({"dealt": "the last one"})]);
    assert!(e.contains("by its number") && e.contains("the last one"), "{e}");
    let e = w.err("lead", "inbox", vec![json!({"dealt": h + 1000})]);
    assert!(e.contains(&format!("no handover {}", h + 1000)), "{e}");
    // None of those marked it: it is still the one handed over
    let again = w.ok("lead", "inbox", vec![]);
    assert_eq!((again["handover"].as_i64(), again["again"].as_bool()), (Some(h), Some(true)));
    // Said so it is understood, it is dealt with
    let done = w.ok("lead", "inbox", vec![json!({"dealt": h})]);
    assert_eq!(done["state"], "NOTHING YET", "{done}");
}

#[test]
fn a_report_from_a_restarted_tab_is_not_the_one_asked_for() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.assign("t1", "claude");
    let (tx, rx) = channel();
    w.o.call(
        Call {
            caller: Some("called-claude".into()),
            incarnation: Some(2),
            method: "report".into(),
            params: vec![json!("done"), json!("s")],
            reply: tx,
        },
        &w.scene,
        &w.named,
        w.limits,
    );
    assert!(rx.try_recv().unwrap().unwrap_err().contains("earlier run"));
}

/// The app was restarted while a worker was at work. Every tab is numbered
/// anew when the app starts -- the ones whose program never stopped too --
/// so a number from before says nothing about the worker's program: its
/// work is not taken for lost, and its report is its own
#[test]
fn work_handed_out_before_the_app_was_restarted_is_still_the_tabs() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.assign("t1", "claude");
    // The same tabs, numbered by another run of the app
    let after = 5 * crate::api::RUN_SPAN + 3;
    for t in w.scene.tabs.iter_mut() {
        t.incarnation = Some(after);
        t.state = TabState::Busy;
    }
    let fx = w.o.tick(&w.scene);
    assert!(!fx.iter().any(|e| matches!(e, Effect::Type { text, .. } if text.contains("mail"))), "the worker was taken for restarted: {fx:?}");
    let (tx, rx) = channel();
    w.o.call(
        Call {
            caller: Some("called-claude".into()),
            incarnation: Some(after),
            method: "report".into(),
            params: vec![json!("done"), json!("Did it.")],
            reply: tx,
        },
        &w.scene,
        &w.named,
        w.limits,
    );
    assert!(rx.try_recv().unwrap().is_ok(), "its report was refused as an earlier run's");
}

#[test]
fn a_report_must_say_how_it_went() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.assign("t1", "claude");
    let e = w.err("claude", "report", vec![json!("it went ok"), json!("s")]);
    assert!(e.contains("done or failed") && e.contains("shikisha report"), "{e}");
}

#[test]
fn only_named_or_opened_tabs_are_given_work() {
    let mut w = World::new();
    w.named.clear();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    let e = w.err("lead", "assign", vec![json!("t1"), json!("claude")]);
    assert!(e.contains("has not named") && e.contains("open_ai_tab"), "{e}");
    // A tab this job opened is its own
    w.o.opened(Some("called-lead"), &w.scene, "claude", &uid("claude"));
    w.assign("t1", "claude");
}

/// The person named a tab that was then closed, and another opened under its
/// id: the new one is not the one named
#[test]
fn a_tab_given_a_named_tabs_id_is_not_named() {
    let mut w = World::new();
    w.named.clear();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    // The tab now called `claude` is somebody new
    w.scene.tabs.iter_mut().find(|t| t.id == "claude").unwrap().uid = "uid-claude-new".into();
    let (tx, rx) = channel();
    w.o.call(
        Call {
            caller: Some("called-lead".into()),
            incarnation: Some(1),
            method: "assign".into(),
            params: vec![json!("t1"), json!("claude")],
            reply: tx,
        },
        &w.scene,
        &[uid("claude")].into_iter().collect(),
        w.limits,
    );
    let e = rx.try_recv().unwrap().unwrap_err();
    assert!(e.contains("has not named"), "{e}");
}

#[test]
fn a_lead_cannot_assign_to_itself_or_to_a_terminal() {
    let mut w = World::new();
    w.named.insert("lead".into());
    w.named.insert("shell".into());
    let mut sh = tab("shell", TabState::Done);
    sh.ai = false;
    w.scene.tabs.push(sh);
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    assert!(w.err("lead", "assign", vec![json!("t1"), json!("lead")]).contains("itself"));
    assert!(w.err("lead", "assign", vec![json!("t1"), json!("<@shell>")]).contains("tab_run"));
}

#[test]
fn a_busy_tab_gets_the_brief_when_it_is_free_and_a_waiting_one_never() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.ok("lead", "task_add", vec![json!("b")]);
    w.set("claude", TabState::Busy);
    let (rx, _) = w.send("lead", "assign", vec![json!("t1"), json!("claude")]);
    assert!(w.o.tick(&w.scene).is_empty(), "nothing typed into a busy tab");
    w.set("claude", TabState::Done);
    let fx = w.o.tick(&w.scene);
    // Claude is told in typed words first, then handed the paste
    assert!(matches!(&fx[0], Effect::Type { lead: Some(l), .. } if l == text::LEAD_LINE));
    w.set("claude", TabState::Busy);
    w.o.tick(&w.scene);
    assert!(rx.try_recv().unwrap().is_ok());

    w.set("codex", TabState::Question);
    let (rx, _) = w.send("lead", "assign", vec![json!("t2"), json!("codex")]);
    w.o.tick(&w.scene);
    let e = rx.try_recv().unwrap().unwrap_err();
    assert!(e.contains("approve"), "{e}");
    // Nothing was tried, so nothing failed: the task is open again
    assert_eq!(w.o.store().unwrap().task(2).unwrap().unwrap().state, "open");
}

/// A worker whose turn ended in an error is said to the lead at once, with
/// what its CLI said and the way on -- not after it has sat quiet a while
/// as "stopped without reporting"
#[test]
fn a_worker_whose_turn_failed_is_raised_at_once_with_its_error() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("Review commit abc.")]);
    w.assign("t1", "codex");
    w.set("codex", TabState::Failed);
    w.scene.tabs.iter_mut().find(|t| t.id == "codex").unwrap().failure =
        Some("Selected model is at capacity. Please try a different model.".into());
    w.o.last_watch = None;
    w.o.tick(&w.scene);
    let inbox = w.ok("lead", "inbox", vec![]);
    let alert = inbox["mail"].as_array().unwrap().iter().find(|m| m["kind"] == "alert").expect("raised").clone();
    let said = alert.to_string();
    assert!(said.contains("ended in an error") && said.contains("at capacity"), "{said}");
    assert!(said.contains("shikisha tell a1"), "the way on is named: {said}");
    // Raised once, however long it stays failed
    w.ok("lead", "inbox", vec![json!({"dealt": inbox["handover"]})]);
    w.o.last_watch = None;
    w.o.tick(&w.scene);
    let again = w.ok("lead", "inbox", vec![]);
    assert!(!again["mail"].as_array().unwrap().iter().any(|m| m["kind"] == "alert"), "{again}");
}

/// A worker that stops without reporting is said to its lead once, not
/// again by the clock -- and again once the lead has told it something and
/// it has stopped without reporting on that
#[test]
fn a_worker_that_stops_without_reporting_is_raised_once_for_each_thing_it_was_told() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("Review commit abc.")]);
    w.assign("t1", "codex");
    w.set("codex", TabState::Done);
    // Looked at, and what the lead was told of since
    let looked = |w: &mut World, idle_for: Duration| -> Vec<String> {
        if let Some(back) = Instant::now().checked_sub(idle_for) {
            w.o.quiet_since.insert(1, back);
        }
        w.o.last_watch = None;
        w.o.tick(&w.scene);
        let inbox = w.ok("lead", "inbox", vec![]);
        let alerts: Vec<String> = inbox["mail"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|m| m["kind"] == "alert")
            .map(|m| m["subject"].as_str().unwrap_or_default().to_string())
            .collect();
        if !inbox["handover"].is_null() {
            w.ok("lead", "inbox", vec![json!({"dealt": inbox["handover"]})]);
        }
        alerts
    };
    assert!(looked(&mut w, Duration::from_secs(10)).is_empty(), "said before it had been left a while");
    let first = looked(&mut w, LEFT + Duration::from_secs(1));
    assert_eq!(first.len(), 1, "{first:?}");
    assert!(first[0].contains("stopped without reporting"), "{first:?}");
    // Ten minutes on, half an hour on: the same silence is not said again
    assert!(looked(&mut w, Duration::from_secs(11 * 60)).is_empty(), "said again by the clock");
    assert!(looked(&mut w, Duration::from_secs(31 * 60)).is_empty(), "said again by the clock");
    // The lead tells it something; it takes that, works, and stops again
    // with no report: a silence of its own, said once
    w.ok("lead", "tell", vec![json!("a1"), json!("Report with shikisha report.")]);
    assert!(looked(&mut w, Duration::from_secs(31 * 60)).is_empty(), "said again over mail the worker has not taken");
    w.ok("codex", "inbox", vec![]);
    let second = looked(&mut w, LEFT + Duration::from_secs(1));
    assert_eq!(second.len(), 1, "not said after the lead told it something: {second:?}");
    assert!(looked(&mut w, Duration::from_secs(31 * 60)).is_empty(), "said again by the clock");
}

/// A worker given up on -- its program looked gone -- that reports after all
/// is not answered "already reported" with what it found thrown away: the
/// lead is handed it, once, and the task stays as it was left
#[test]
fn a_report_that_comes_after_its_assignment_was_given_up_on_reaches_the_lead() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("Review commit abc.")]);
    w.assign("t1", "codex");
    w.set("codex", TabState::Exited);
    w.o.last_watch = None;
    w.o.tick(&w.scene);
    assert_eq!(w.o.store().unwrap().task(1).unwrap().unwrap().state, "open", "the lost task is not open again");
    let inbox = w.ok("lead", "inbox", vec![]);
    w.ok("lead", "inbox", vec![json!({"dealt": inbox["handover"]})]);

    // It was there all along, and reports
    w.set("codex", TabState::Done);
    let said = w.ok("codex", "report", vec![json!("done"), json!("Read the commit."), json!("An off-by-one in the loop."), json!("nothing")]);
    assert_eq!(said["state"], "ended before this report", "{said}");
    assert!(said["next"][0].as_str().unwrap().contains("lead has been handed"), "{said}");
    let inbox = w.ok("lead", "inbox", vec![]);
    let note = inbox["mail"].as_array().unwrap().iter().find(|m| m["kind"] == "note").expect("the lead is not handed the late report").to_string();
    assert!(note.contains("A late report on a1") && note.contains("An off-by-one in the loop."), "{note}");
    assert_eq!(w.o.store().unwrap().task(1).unwrap().unwrap().state, "open", "a late report changed the task");
    w.ok("lead", "inbox", vec![json!({"dealt": inbox["handover"]})]);

    // Said twice, it is handed over once
    w.ok("codex", "report", vec![json!("done"), json!("Read the commit."), json!("An off-by-one in the loop."), json!("nothing")]);
    let again = w.ok("lead", "inbox", vec![]);
    assert!(!again["mail"].as_array().into_iter().flatten().any(|m| m["kind"] == "note"), "{again}");
}

/// A worker given up on twice, on two tasks, that reports on the first by
/// name is heard about the first -- not about the one it was on last
#[test]
fn a_late_report_is_about_the_assignment_it_names() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("First.")]);
    w.ok("lead", "task_add", vec![json!("Second.")]);
    let lose = |w: &mut World, task: &str| {
        w.set("codex", TabState::Done);
        w.assign(task, "codex");
        w.set("codex", TabState::Exited);
        w.o.last_watch = None;
        w.o.tick(&w.scene);
        let inbox = w.ok("lead", "inbox", vec![]);
        w.ok("lead", "inbox", vec![json!({"dealt": inbox["handover"]})]);
    };
    lose(&mut w, "t1");
    lose(&mut w, "t2");
    w.set("codex", TabState::Done);
    let said = w.ok("codex", "report", vec![json!("done"), json!("Did the first."), json!({"assignment": "a1"})]);
    assert_eq!(said["assignment"], "a1", "{said}");
    let inbox = w.ok("lead", "inbox", vec![]);
    let note = inbox["mail"].as_array().unwrap().iter().find(|m| m["kind"] == "note").expect("not handed to the lead").to_string();
    assert!(note.contains("A late report on a1 (t1)") && note.contains("Did the first."), "{note}");
    w.ok("lead", "inbox", vec![json!({"dealt": inbox["handover"]})]);
    // On a third task now, it reports on the second by name: heard as a
    // late report on the second, and the third is still its own
    w.ok("lead", "task_add", vec![json!("Third.")]);
    w.assign("t3", "codex");
    let said = w.ok("codex", "report", vec![json!("failed"), json!("Could not do the second."), json!({"assignment": "a2"})]);
    assert_eq!(said["state"], "ended before this report", "{said}");
    assert_eq!(said["assignment"], "a2", "{said}");
    // ...and it is not told to stop: it has the third in hand
    assert!(said["next"].to_string().contains("still on a3") && !said["next"].to_string().contains("Stop here"), "{said}");
    let inbox = w.ok("lead", "inbox", vec![]);
    assert!(inbox["mail"].to_string().contains("A late report on a2 (t2)"), "{inbox}");
    w.ok("lead", "inbox", vec![json!({"dealt": inbox["handover"]})]);
    let said = w.ok("codex", "report", vec![json!("done"), json!("Did the third.")]);
    assert_eq!(said["assignment"], "a3", "{said}");
    // An assignment that was never this tab's is not its to report on
    let (rx, _) = w.send("claude", "report", vec![json!("done"), json!("Not mine."), json!({"assignment": "a1"})]);
    assert!(rx.try_recv().unwrap().is_err(), "a tab reported on another tab's assignment");
}

/// A lead that is there again takes back what was said of its being gone,
/// though the app was started again in between: its going again is said
#[test]
fn a_lead_gone_again_after_the_app_restarted_is_said_again() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("ship it")]);
    let told = |w: &mut World| -> usize {
        w.o.leaderless_since.insert(1, Instant::now().checked_sub(LEFT + Duration::from_secs(1)).unwrap());
        w.o.last_watch = None;
        w.o.tick(&w.scene).into_iter().filter(|e| matches!(e, Effect::Person { .. })).count()
    };
    w.set("lead", TabState::Exited);
    assert_eq!(told(&mut w), 1);
    // The app starts again: what this run knew of since when is gone, what
    // was said is kept. The lead is there when it is first looked at
    w.o.leaderless_since.clear();
    w.set("lead", TabState::Busy);
    w.o.last_watch = None;
    w.o.tick(&w.scene);
    // ...and goes again
    w.set("lead", TabState::Exited);
    assert_eq!(told(&mut w), 1, "what was said before the restart keeps its going again from being said");
}

#[test]
fn codex_is_handed_the_paste_alone() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    let (_rx, _) = w.send("lead", "assign", vec![json!("t1"), json!("codex")]);
    let fx = w.o.tick(&w.scene);
    assert!(matches!(&fx[0], Effect::Type { lead: None, .. }), "{fx:?}");
}

#[test]
fn a_question_reaches_the_lead_and_its_answer_the_worker() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.assign("t1", "claude");
    let (ask, _) = w.send("claude", "ask_lead", vec![json!("Which branch?"), json!({"choices": ["main", "dev"]})]);
    assert!(ask.try_recv().is_err(), "held until answered");
    let inbox = w.ok("lead", "inbox", vec![]);
    assert_eq!(inbox["mail"][0]["kind"], "question");
    let q = inbox["mail"][0]["question"].as_str().unwrap().to_string();
    assert!(inbox["next"][0].as_str().unwrap().contains(&format!("answer {q}")));
    w.ok("lead", "answer", vec![json!(q), json!("dev")]);
    w.o.tick(&w.scene);
    assert_eq!(ask.try_recv().unwrap().unwrap()["answer"], "dev");
}

#[test]
fn a_question_outlives_its_wait_and_is_resumed() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.assign("t1", "claude");
    let (ask, _) = w.send("claude", "ask_lead", vec![json!("Which?"), json!({"wait_ms": 0})]);
    w.o.tick(&w.scene);
    let v = ask.try_recv().unwrap().unwrap();
    assert_eq!(v["state"], "NOTHING YET");
    assert!(v["next"][0].as_str().unwrap().contains("resume"));
    w.ok("lead", "answer", vec![json!("q1"), json!("this one")]);
    let v = w.ok("claude", "ask_lead", vec![json!({"resume": "q1"})]);
    assert_eq!(v["answer"], "this one");
}

#[test]
fn a_tab_with_mail_and_nothing_to_do_is_told_once() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.assign("t1", "claude");
    w.ok("claude", "report", vec![json!("failed"), json!("Could not build."), json!("Linker error."), json!("A fix for the linker.")]);
    // The lead is busy: nothing typed
    assert!(w.o.tick(&w.scene).is_empty());
    w.set("lead", TabState::Done);
    let fx = w.o.tick(&w.scene);
    assert_eq!(
        fx,
        vec![Effect::Type { tab: uid("lead"), lead: None, text: text::mail_line(1) }]
    );
    assert!(w.o.tick(&w.scene).is_empty(), "told once");
}

/// Told of its mail and never coming for it, a tab is told again after a
/// while -- the line may have been lost on a busy screen, or with an AI's
/// memory of the turn it arrived in -- and after a few times is left alone
#[test]
fn a_tab_that_does_not_come_for_its_mail_is_told_again_a_few_times() {
    let mut w = World::new();
    w.o.mail_tab(&uid("codex"), "claude", "The reply of <@claude>", "Done.");
    let told = vec![Effect::Type { tab: uid("codex"), lead: None, text: text::mail_line(1) }];
    let age = |w: &mut World, ms: i64| w.o.store().unwrap().age_tellings(ms);
    assert_eq!(w.o.tick(&w.scene), told);
    w.o.typed(&uid("codex"), true);
    assert!(w.o.tick(&w.scene).is_empty(), "told twice in a row");
    // Not yet a while
    age(&mut w, db::TOLD_AGAIN_MS - 60_000);
    assert!(w.o.tick(&w.scene).is_empty(), "told again too soon");
    // A while: again, and the same goes for the time after
    for again in 2..=db::TOLD_TIMES {
        age(&mut w, db::TOLD_AGAIN_MS);
        assert_eq!(w.o.tick(&w.scene), told, "not told a {again}th time");
        w.o.typed(&uid("codex"), true);
        assert!(w.o.tick(&w.scene).is_empty());
    }
    // ...and then no more, however long it sits
    age(&mut w, db::TOLD_AGAIN_MS * 100);
    assert!(w.o.tick(&w.scene).is_empty(), "a tab that will not read its mail is told for ever");
    // New mail is its own: told of at once, with what is still unread beside it not counted again
    w.o.mail_tab(&uid("codex"), "claude", "Another", "More.");
    assert_eq!(w.o.tick(&w.scene), told, "new mail in a box that was given up on is not told of");
}

/// A tab somebody is typing into is not typed into by a job: a line about
/// mail put into a prompt half written would be sent along with their words.
/// It waits until their hands are off, and is said then
#[test]
fn nothing_is_typed_into_a_tab_a_person_is_typing_in() {
    let mut w = World::new();
    w.o.mail_tab(&uid("codex"), "claude", "The reply of <@claude>", "Done.");
    let typing = |w: &mut World, on: bool| {
        for t in w.scene.tabs.iter_mut().filter(|t| t.uid == uid("codex")) {
            t.being_typed_in = on;
        }
    };
    typing(&mut w, true);
    assert!(w.o.tick(&w.scene).is_empty(), "a line was typed over what a person was writing");
    typing(&mut w, false);
    assert_eq!(w.o.tick(&w.scene), vec![Effect::Type { tab: uid("codex"), lead: None, text: text::mail_line(1) }]);
}

/// The line saying there is mail did not go in (its terminal's line had
/// gone, say): the mail is pointed out again, once (a review, 2026-10-20)
#[test]
fn a_line_about_mail_that_did_not_go_in_is_said_again() {
    let mut w = World::new();
    w.o.mail_tab(&uid("codex"), "claude", "The reply of <@claude>", "Done.");
    let told = vec![Effect::Type { tab: uid("codex"), lead: None, text: text::mail_line(1) }];
    assert_eq!(w.o.tick(&w.scene), told);
    w.o.typed(&uid("codex"), false);
    assert_eq!(w.o.tick(&w.scene), told, "said again");
    w.o.typed(&uid("codex"), true);
    assert!(w.o.tick(&w.scene).is_empty(), "went in: said once");
    // On its way when the app closed: nothing is written down as told, and
    // the app that comes up next says it
    w.o.mail_tab(&uid("codex"), "claude", "Another", "More.");
    assert_eq!(w.o.tick(&w.scene).len(), 1);
    assert!(w.o.tick(&w.scene).is_empty(), "not twice while on its way");
    w.o.telling.clear();
    assert_eq!(w.o.tick(&w.scene).len(), 1, "said by the next app");
}

/// Mail handed over to a wait whose caller had gone is in nobody's hands:
/// once it has been out for a while with nothing dealt with, its tab is told
/// all the same (a review, 2026-10-20)
#[test]
fn mail_handed_to_nobody_is_pointed_out_after_a_while() {
    let mut w = World::new();
    w.o.mail_tab(&uid("codex"), "claude", "The reply of <@claude>", "Done.");
    let inbox = db::tab_box(&uid("codex"));
    assert!(w.o.store().unwrap().hand_over(&inbox, None).unwrap().is_some());
    assert!(w.o.tick(&w.scene).is_empty(), "in its reader's hands for now");
    w.o.store().unwrap().age_handovers(GIVEN_TRUSTED.as_millis() as i64 + 1000);
    assert_eq!(w.o.tick(&w.scene), vec![Effect::Type { tab: uid("codex"), lead: None, text: text::mail_line(1) }]);
    w.o.typed(&uid("codex"), true);
    assert!(w.o.tick(&w.scene).is_empty(), "once");
    // Taken again, as an AI does: in its hands from then, not pointed out
    w.o.store().unwrap().age_handovers(GIVEN_TRUSTED.as_millis() as i64 + 1000);
    w.o.mail_tab(&uid("codex"), "lead", "Another", "More.");
    assert!(w.o.store().unwrap().hand_over(&inbox, None).unwrap().is_some_and(|h| h.again));
    assert!(w.o.tick(&w.scene).is_empty(), "handed over again just now");
}

/// A lead told of its job's mail and of a reply of its own at once: the line
/// that did not go in is the one whose box is pointed out again (a review,
/// 2026-10-20)
#[test]
fn each_line_about_mail_is_answered_for_its_own_box() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.assign("t1", "claude");
    w.ok("claude", "report", vec![json!("done"), json!("Built it."), json!("Nothing odd."), json!("nothing")]);
    w.o.mail_tab(&uid("lead"), "codex", "The reply of <@codex>", "Clean.");
    w.set("lead", TabState::Done);
    assert_eq!(w.o.tick(&w.scene).len(), 2, "both boxes told");
    // The first line did not go in, the second did
    w.o.typed(&uid("lead"), false);
    w.o.typed(&uid("lead"), true);
    assert_eq!(w.o.tick(&w.scene).len(), 1, "one box told again");
    w.o.typed(&uid("lead"), true);
    assert!(w.o.tick(&w.scene).is_empty());
}

/// A job's lead asked another tab outside the job, and the reply came after
/// the call: it reads that reply with the inbox it is told to read, then its
/// job's mail (a review, 2026-10-20: the reply was in the tab's own box,
/// and `inbox` read only the job's)
#[test]
fn a_lead_reads_a_reply_to_its_own_ask_in_its_inbox() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.assign("t1", "claude");
    w.ok("claude", "report", vec![json!("done"), json!("Built it."), json!("Nothing odd."), json!("nothing")]);
    w.o.mail_tab(&uid("lead"), "codex", "The reply of <@codex>", "The branch is clean.");
    let first = w.ok("lead", "inbox", vec![]);
    assert_eq!(first["mail"][0]["text"], "The branch is clean.", "{first}");
    let h = first["handover"].as_i64().unwrap();
    let then = w.ok("lead", "inbox", vec![json!({"dealt": h})]);
    assert_eq!(then["mail"][0]["kind"], "report", "{then}");
    // Said twice, its answer lost on the way: still fine
    w.ok("lead", "inbox", vec![json!({"dealt": h})]);
}

/// The person went to another desk: the job's tabs go on running there, and
/// the clock's work is done for them as for tabs in front (2026-10-20: a
/// reply came into the inbox of a tab on a desk not in front, and nothing
/// told it)
#[test]
fn a_tab_on_a_desk_not_in_front_is_told_of_its_mail_and_its_work_goes_on() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.ok("lead", "task_add", vec![json!("b")]);
    w.assign("t1", "claude");
    w.assign("t2", "codex");
    w.ok("claude", "report", vec![json!("done"), json!("Built it."), json!("Nothing odd."), json!("nothing")]);
    for t in &mut w.scene.tabs {
        t.here = false;
    }
    w.set("lead", TabState::Done);
    // The look for what is left undone is due too
    w.o.last_watch = None;
    let fx = w.o.tick(&w.scene);
    assert_eq!(fx, vec![Effect::Type { tab: uid("lead"), lead: None, text: text::mail_line(1) }]);
    // A name is read on the desk in front only
    assert!(w.scene.by_id("codex").is_none());
    assert!(w.scene.by_uid(&uid("codex")).is_some());
    // Its worker still at work there was not taken for closed
    for t in &mut w.scene.tabs {
        t.here = true;
    }
    let inbox = w.ok("lead", "inbox", vec![]);
    assert_eq!(inbox["mail"].as_array().map(Vec::len), Some(1), "{inbox}");
    assert!(!inbox.to_string().contains("was closed"), "{inbox}");
}

#[test]
fn a_lead_waiting_on_its_inbox_is_not_told_through_the_screen() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.assign("t1", "claude");
    w.set("lead", TabState::Done);
    let (rx, _) = w.send("lead", "inbox", vec![json!("wait")]);
    w.ok("claude", "report", vec![json!("done"), json!("s")]);
    let fx = w.o.tick(&w.scene);
    assert!(fx.is_empty(), "{fx:?}");
    assert!(rx.try_recv().unwrap().is_ok());
}

#[test]
fn a_worker_that_dies_is_reported_and_its_task_is_open_again() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.assign("t1", "claude");
    w.set("claude", TabState::Exited);
    w.o.last_watch = None;
    w.o.tick(&w.scene);
    let inbox = w.ok("lead", "inbox", vec![]);
    assert_eq!(inbox["mail"][0]["kind"], "alert");
    assert!(inbox["mail"][0]["text"].as_str().unwrap().contains("assign t1"));
    assert_eq!(w.o.store().unwrap().task(1).unwrap().unwrap().state, "open");
}

#[test]
fn a_worker_waiting_for_the_person_tells_the_lead_and_the_person_once() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.assign("t1", "claude");
    w.set("claude", TabState::Question);
    w.o.last_watch = None;
    let fx = w.o.tick(&w.scene);
    assert!(fx.iter().any(|e| matches!(e, Effect::Person { .. })));
    w.o.last_watch = None;
    let fx = w.o.tick(&w.scene);
    assert!(!fx.iter().any(|e| matches!(e, Effect::Person { .. })), "once");
}

/// A job whose lead is gone is said to the person, once, after it has been
/// gone a while -- and again if the lead comes back and goes once more
#[test]
fn a_job_whose_lead_is_gone_is_said_to_the_person_once() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("ship it")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.assign("t1", "claude");
    let looked = |w: &mut World, gone_for: Option<Duration>| -> Vec<String> {
        if let Some(back) = gone_for.and_then(|d| Instant::now().checked_sub(d)) {
            w.o.leaderless_since.insert(1, back);
        }
        w.o.last_watch = None;
        w.o.tick(&w.scene).into_iter().filter_map(|e| match e { Effect::Person { text } => Some(text), _ => None }).collect()
    };
    assert!(looked(&mut w, None).is_empty(), "said of a job whose lead is there");
    // Its program ended: not said at once (a tab is started again in a moment)
    w.set("lead", TabState::Exited);
    assert!(looked(&mut w, None).is_empty(), "said before it had been gone a while");
    let said = looked(&mut w, Some(LEFT + Duration::from_secs(1)));
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("j1") && said[0].contains("ship it"), "{said:?}");
    assert!(looked(&mut w, Some(Duration::from_secs(3600))).is_empty(), "said again by the clock");
    // Back, then closed for good: a new going, said once more
    w.set("lead", TabState::Busy);
    assert!(looked(&mut w, None).is_empty());
    w.scene.tabs.retain(|t| t.id != "lead");
    assert!(looked(&mut w, None).is_empty());
    assert_eq!(looked(&mut w, Some(LEFT + Duration::from_secs(1))).len(), 1, "a lead closed after it came back is not said");
}

#[test]
fn nesting_stops_at_the_depth_allowed() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.assign("t1", "claude");
    // The worker tries to lead a job of its own
    let e = w.err("claude", "job_open", vec![json!("sub")]);
    assert!(e.contains("yourself"), "{e}");
    w.limits.max_depth = 2;
    w.ok("claude", "job_open", vec![json!("sub")]);
}

#[test]
fn the_number_of_assignments_is_capped() {
    let mut w = World::new();
    w.limits.max_assignments = 1;
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.ok("lead", "task_add", vec![json!("b")]);
    w.assign("t1", "claude");
    let e = w.err("lead", "assign", vec![json!("t2"), json!("codex")]);
    assert!(e.contains("used 1 of its 1"), "{e}");
}

#[test]
fn a_decision_for_the_person_holds_the_task_and_the_answer_reaches_the_lead() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("merge to main")]);
    let (rx, fx) = w.send("lead", "decision_open", vec![json!("t1"), json!("Merge to main?"), json!({"choices": ["yes", "no"], "to": "person"})]);
    rx.try_recv().unwrap().unwrap();
    assert!(fx.iter().any(|e| matches!(e, Effect::Person { .. })));
    assert!(w.err("lead", "decision_make", vec![json!("d1"), json!("yes")]).contains("person's to decide"));
    assert!(w.err("lead", "assign", vec![json!("t1"), json!("claude")]).contains("held"));
    w.o.make_decision(1, "yes", "person").unwrap();
    let inbox = w.ok("lead", "inbox", vec![]);
    assert_eq!(inbox["mail"][0]["kind"], "decision");
    assert_eq!(inbox["mail"][0]["choice"], "yes");
}

#[test]
fn notes_reach_one_worker_or_all_of_them() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.ok("lead", "task_add", vec![json!("b")]);
    w.assign("t1", "claude");
    w.assign("t2", "codex");
    assert_eq!(w.ok("lead", "tell", vec![json!("workers"), json!("stop touching main.rs")])["sent"].as_array().unwrap().len(), 2);
    assert_eq!(w.ok("lead", "tell", vec![json!("workers:codex"), json!("x")])["sent"], json!(["a2"]));
    let got = w.ok("codex", "inbox", vec![]);
    assert_eq!(got["mail"].as_array().unwrap().len(), 2);
    // A worker's note goes to its lead
    w.ok("claude", "tell", vec![json!("lead"), json!("halfway")]);
    assert!(w.o.store().unwrap().unread("job:1").unwrap().iter().any(|m| m.body == "halfway"));
}

#[test]
fn stopping_a_worker_it_opened_closes_the_tab_if_it_will_not_stop() {
    let mut w = World::new();
    w.named.clear();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.o.opened(Some("called-lead"), &w.scene, "claude", &uid("claude"));
    w.assign("t1", "claude");
    let (rx, fx) = w.send("lead", "stop", vec![json!("a1")]);
    rx.try_recv().unwrap().unwrap();
    assert_eq!(fx, vec![Effect::Esc { tab: uid("claude") }]);
    assert_eq!(w.o.store().unwrap().task(1).unwrap().unwrap().state, "held");
    w.o.stopping[0].since -= STOP_GRACE;
    // On a desk not in front: its name means nothing there, so it waits
    w.scene.tabs.iter_mut().find(|t| t.id == "claude").unwrap().here = false;
    w.o.last_watch = None;
    let fx = w.o.tick(&w.scene);
    assert!(!fx.contains(&Effect::Close { tab: uid("claude") }), "{fx:?}");
    // Its desk shown, still busy after the grace: closed
    w.scene.tabs.iter_mut().find(|t| t.id == "claude").unwrap().here = true;
    w.o.last_watch = None;
    let fx = w.o.tick(&w.scene);
    assert!(fx.contains(&Effect::Close { tab: uid("claude") }), "{fx:?}");
}

#[test]
fn a_tab_the_person_typed_into_is_not_closed_by_the_job() {
    let mut w = World::new();
    w.named.clear();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.o.opened(Some("called-lead"), &w.scene, "claude", &uid("claude"));
    w.assign("t1", "claude");
    w.ok("claude", "report", vec![json!("done"), json!("s")]);
    w.o.person_typed(&uid("claude"));
    let (rx, fx) = w.send("lead", "let_go", vec![json!("a1")]);
    let v = rx.try_recv().unwrap().unwrap();
    assert_eq!(v["closed"], false);
    assert!(v["kept_because"].as_str().unwrap().contains("person"));
    assert!(fx.is_empty());
}

#[test]
fn every_answer_says_what_to_do_next() {
    let mut w = World::new();
    assert!(w.ok("lead", "job_open", vec![json!("x")])["next"][0].as_str().unwrap().starts_with("shikisha task_add"));
    assert!(w.ok("lead", "task_add", vec![json!("a")])["next"][0].as_str().unwrap().starts_with("shikisha assign t1"));
    let s = w.ok("lead", "job_status", vec![]);
    assert!(s["next"][0].as_str().unwrap().starts_with("shikisha assign t1"), "{s}");
    // A refusal says how to put it right
    let e = w.err("lead", "assign", vec![json!("t1")]);
    assert!(e.contains("shikisha assign t1 <tab>"), "{e}");
}

#[test]
fn a_tab_that_leads_nothing_is_told_how_to_start() {
    let mut w = World::new();
    let e = w.err("lead", "task_add", vec![json!("a")]);
    assert!(e.contains("shikisha job_open"), "{e}");
}

#[test]
fn a_far_tab_whose_machine_is_agreed_to_is_woken_and_briefed_once_its_bridge_is_up() {
    let mut w = World::new();
    let mut far = tab("remote", TabState::Wait);
    far.far = true;
    far.reachable = false;
    far.bridge = true;
    w.scene.tabs.push(far);
    w.named.insert("remote".into());
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    let (rx, _) = w.send("lead", "assign", vec![json!("t1"), json!("remote")]);
    let fx = w.o.tick(&w.scene);
    assert_eq!(fx, vec![Effect::Wake { tab: uid("remote") }], "its machine is opened, nothing typed yet");
    assert!(w.o.tick(&w.scene).is_empty(), "opened once");
    w.scene.tabs.iter_mut().find(|t| t.id == "remote").unwrap().reachable = true;
    let fx = w.o.tick(&w.scene);
    assert!(fx.iter().any(|e| matches!(e, Effect::Type { tab, .. } if *tab == uid("remote"))), "{fx:?}");
    w.set("remote", TabState::Busy);
    w.o.tick(&w.scene);
    assert!(rx.try_recv().unwrap().is_ok());
}

#[test]
fn far_tabs_without_the_relay_are_refused_with_the_way_to_install_it() {
    let mut w = World::new();
    let mut far = tab("remote", TabState::Done);
    far.far = true;
    far.reachable = false;
    w.scene.tabs.push(far);
    w.named.insert("remote".into());
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    let e = w.err("lead", "assign", vec![json!("t1"), json!("remote")]);
    assert!(e.contains("bridge") && e.contains("ask_tab"), "{e}");
}

#[test]
fn a_second_wait_on_an_inbox_takes_over_from_one_left_behind() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    let (first, _) = w.send("lead", "inbox", vec![json!("wait")]);
    let (second, _) = w.send("lead", "inbox", vec![json!("wait")]);
    assert!(first.try_recv().unwrap().unwrap_err().contains("took over"));
    assert!(second.try_recv().is_err(), "the new one is waiting");
}

#[test]
fn a_worker_that_reports_before_it_is_seen_starting_has_done_the_work() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    let (rx, _) = w.send("lead", "assign", vec![json!("t1"), json!("claude")]);
    w.o.tick(&w.scene);
    // The report arrives while the tab still reads as it did before
    assert_eq!(w.ok("claude", "report", vec![json!("done"), json!("done fast")])["state"], "reported");
    w.set("claude", TabState::Busy);
    w.o.tick(&w.scene);
    let v = rx.try_recv().unwrap().expect("the assign is answered as done, not refused");
    assert!(v["why"].as_str().unwrap().contains("already reported"), "{v}");
    assert_eq!(w.o.store().unwrap().task(1).unwrap().unwrap().state, "done");
}

#[test]
fn a_report_keeps_what_was_done_found_and_left_apart() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.assign("t1", "claude");
    // Said in whatever words an AI reaches for, positionally or by name
    w.ok("claude", "report", vec![json!("succeeded"), json!({"did": "Fixed sum()", "found": "avg() is wrong too", "left": "avg()"})]);
    let t = w.o.store().unwrap().task(1).unwrap().unwrap();
    let r = t.result.unwrap();
    assert_eq!((r["outcome"].as_str(), r["did"].as_str(), r["left"].as_str()), (Some("done"), Some("Fixed sum()"), Some("avg()")));
    let mail = w.ok("lead", "inbox", vec![]);
    let text = mail["mail"][0]["text"].as_str().unwrap();
    assert!(text.contains("Did: Fixed sum()") && text.contains("Found: avg() is wrong too") && text.contains("Left: avg()"), "{text}");
}

#[test]
fn a_report_without_what_was_done_says_how_to_write_one() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.assign("t1", "claude");
    let e = w.err("claude", "report", vec![json!("done")]);
    assert!(e.contains("shikisha report done \"<what you did>\""), "{e}");
}

#[test]
fn a_job_with_work_left_undone_does_not_close() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.ok("lead", "task_add", vec![json!("b"), json!({"waits_on": ["t1"]})]);
    let e = w.err("lead", "job_close", vec![json!("done")]);
    assert!(e.contains("t1 has not been handed") && e.contains("shikisha assign t1"), "{e}");
    assert!(e.contains("t2 waits on t1") && e.contains("task_drop t2"), "{e}");
    // Taken out on purpose, with why: then it closes
    let v = w.ok("lead", "task_drop", vec![json!("t1"), json!("the person fixed it by hand")]);
    assert!(v["note"].as_str().unwrap().contains("t2"), "{v}");
    assert!(w.err("lead", "task_drop", vec![json!("t1")]).contains("why"));
    w.ok("lead", "task_drop", vec![json!("t2"), json!("nothing to review")]);
    assert_eq!(w.ok("lead", "job_close", vec![json!("nothing was needed")])["state"], "closed");
}

#[test]
fn a_failed_or_stopped_task_is_tried_again_by_assigning_it_again() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.assign("t1", "claude");
    w.ok("claude", "report", vec![json!("failed"), json!("Could not build.")]);
    w.ok("lead", "let_go", vec![json!("a1")]);
    w.set("claude", TabState::Done);
    w.assign("t1", "claude");
    let (rx, _) = w.send("lead", "stop", vec![json!("a2")]);
    rx.try_recv().unwrap().unwrap();
    assert_eq!(w.o.store().unwrap().task(1).unwrap().unwrap().state, "held");
    w.set("claude", TabState::Done);
    w.assign("t1", "claude");
    assert_eq!(w.o.store().unwrap().task(1).unwrap().unwrap().state, "working");
}

#[test]
fn the_person_stopping_a_job_ends_it() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.ok("lead", "task_add", vec![json!("b")]);
    w.assign("t1", "claude");
    let (wait, _) = w.send("lead", "inbox", vec![json!("wait")]);
    let fx = w.o.stop_job(1, &w.scene);
    assert!(fx.contains(&Effect::Esc { tab: uid("claude") }), "{fx:?}");
    // The wait it was holding hears of it at once
    let v = wait.try_recv().unwrap().unwrap();
    assert_eq!(v["state"], "STOPPED");
    // Nothing more can be handed out in it, and its card is gone
    assert!(w.err("lead", "assign", vec![json!("t2"), json!("codex")]).contains("closed"));
    assert_eq!(w.o.board(&w.scene), json!([]));
    assert!(w.err("lead", "task_add", vec![json!("c")]).contains("job_open"));
}

#[test]
fn a_lead_not_waiting_hears_of_the_stop_in_its_own_mail() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.o.stop_job(1, &w.scene);
    let v = w.ok("lead", "inbox", vec![]);
    assert_eq!(v["mail"][0]["kind"], "alert");
    assert!(v["mail"][0]["text"].as_str().unwrap().contains("start a new job"), "{v}");
}

#[test]
fn every_command_answers_with_what_to_do_next() {
    let mut w = World::new();
    let mut said: Vec<(String, Value)> = Vec::new();
    let mut ok = |w: &mut World, from: &str, m: &str, p: Vec<Value>| {
        let v = w.ok(from, m, p);
        said.push((m.to_string(), v.clone()));
        v
    };
    ok(&mut w, "lead", "job_open", vec![json!("x")]);
    ok(&mut w, "lead", "task_add", vec![json!("a")]);
    ok(&mut w, "lead", "task_add", vec![json!("b")]);
    ok(&mut w, "lead", "task_list", vec![]);
    ok(&mut w, "lead", "job_status", vec![]);
    w.assign("t1", "claude");
    ok(&mut w, "lead", "tell", vec![json!("a1"), json!("hi")]);
    ok(&mut w, "claude", "tell", vec![json!("lead"), json!("halfway")]);
    ok(&mut w, "claude", "inbox", vec![json!("peek")]);
    ok(&mut w, "claude", "inbox", vec![]);
    ok(&mut w, "claude", "report", vec![json!("done"), json!("did it")]);
    ok(&mut w, "lead", "inbox", vec![json!("peek")]);
    let h = ok(&mut w, "lead", "inbox", vec![]);
    ok(&mut w, "lead", "inbox", vec![json!({"dealt": h["handover"]})]);
    ok(&mut w, "lead", "keep", vec![json!("a1")]);
    ok(&mut w, "lead", "decision_open", vec![json!("t2"), json!("go on?"), json!({"choices": ["yes", "no"]})]);
    ok(&mut w, "lead", "decision_make", vec![json!("d1"), json!("no")]);
    ok(&mut w, "lead", "task_drop", vec![json!("t2"), json!("not needed")]);
    let h = ok(&mut w, "lead", "inbox", vec![]);
    ok(&mut w, "lead", "inbox", vec![json!({"dealt": h["handover"]})]);
    ok(&mut w, "lead", "let_go", vec![json!("a1")]);
    ok(&mut w, "lead", "job_close", vec![json!("done")]);
    for (m, v) in &said {
        assert!(v["next"].as_array().is_some_and(|n| !n.is_empty()), "{m} answered without next: {v}");
    }
    let seen: HashSet<&str> = said.iter().map(|(m, _)| m.as_str()).collect();
    for m in METHODS {
        // Held commands are answered later, and checked where they are played
        let later = ["assign", "ask_lead", "answer", "stop"].contains(&m);
        assert!(seen.contains(m) || later, "{m} is not checked for next here");
    }
}

#[test]
fn a_stopped_tab_given_new_work_is_not_closed_for_the_old() {
    let mut w = World::new();
    w.named.clear();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.ok("lead", "task_add", vec![json!("b")]);
    w.o.opened(Some("called-lead"), &w.scene, "claude", &uid("claude"));
    w.assign("t1", "claude");
    let (rx, _) = w.send("lead", "stop", vec![json!("a1")]);
    rx.try_recv().unwrap().unwrap();
    // Within the grace, the lead hands the same tab its next task
    w.set("claude", TabState::Done);
    w.assign("t2", "claude");
    w.o.stopping[0].since -= STOP_GRACE;
    w.o.last_watch = None;
    let fx = w.o.tick(&w.scene);
    assert!(!fx.contains(&Effect::Close { tab: uid("claude") }), "{fx:?}");
}

#[test]
fn a_stopped_tab_whose_next_task_is_already_done_is_not_closed_either() {
    let mut w = World::new();
    w.named.clear();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.ok("lead", "task_add", vec![json!("b")]);
    w.o.opened(Some("called-lead"), &w.scene, "claude", &uid("claude"));
    w.assign("t1", "claude");
    let (rx, _) = w.send("lead", "stop", vec![json!("a1")]);
    rx.try_recv().unwrap().unwrap();
    w.set("claude", TabState::Done);
    w.assign("t2", "claude");
    // Quick work: reported within the grace, and the tab is still busy
    // writing its last words when the grace is up
    w.ok("claude", "report", vec![json!("done"), json!("did it")]);
    w.set("claude", TabState::Busy);
    w.o.stopping[0].since -= STOP_GRACE;
    w.o.last_watch = None;
    let fx = w.o.tick(&w.scene);
    assert!(!fx.contains(&Effect::Close { tab: uid("claude") }), "{fx:?}");
}

#[test]
fn a_decision_is_not_asked_in_a_job_the_person_stopped() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.o.stop_job(1, &w.scene);
    let (rx, fx) = w.send("lead", "decision_open", vec![json!("t1"), json!("merge?"), json!({"to": "person"})]);
    assert!(rx.try_recv().unwrap().unwrap_err().contains("closed"));
    assert!(fx.is_empty(), "nobody is notified of a question with nowhere to answer it");
}

/// A tab that draws the name of a tab closed before it is somebody else: it
/// leads none of the first one's jobs, is on none of its tasks and reads none
/// of its mail -- and what is said about the first still says its name
#[test]
fn a_tab_given_a_closed_tabs_name_is_handed_none_of_its_work() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("x")]);
    w.ok("lead", "task_add", vec![json!("a")]);
    w.assign("t1", "claude");
    w.o.mail_tab(&uid("claude"), "codex", "a reply", "for the first claude");
    // Both close; two new tabs draw their names
    for t in w.scene.tabs.iter_mut().filter(|t| t.id == "lead" || t.id == "claude") {
        t.uid = format!("{}-again", t.uid);
    }
    let e = w.err("lead", "task_add", vec![json!("b")]);
    assert!(e.contains("leads no open job"), "{e}");
    let e = w.err("claude", "report", vec![json!("done"), json!("s")]);
    assert!(e.contains("no assignment"), "{e}");
    let v = w.ok("claude", "inbox", vec![]);
    assert!(!v.to_string().contains("for the first claude"), "{v}");
    // The first claude is gone: its task is lost, said with its name
    let fx = w.o.tick(&w.scene);
    assert!(fx.iter().all(|e| !matches!(e, Effect::Type { tab, .. } if *tab == uid("claude-again"))), "{fx:?}");
    let board = w.o.board(&w.scene);
    assert_eq!(board[0]["lead"], uid("lead"), "{board}");
}

/// The command that opens a tab in a folder writes a Windows folder with `/`,
/// which survives the shell of an AI on Windows; a server's folder is left
/// as it is
#[test]
fn a_tab_is_opened_in_a_folder_written_the_way_a_shell_keeps_it() {
    let back = char::from(92).to_string();
    let windows = ["C:", "work", "repo", "fix-x"].join(&back);
    assert_eq!(open_in(&windows), r#"shikisha open_ai_tab <claude|codex|gemini> '{"folder":"C:/work/repo/fix-x"}'"#);
    let share = format!("{back}{back}server{back}projects{back}x");
    assert_eq!(open_in(&share), r#"shikisha open_ai_tab <claude|codex|gemini> '{"folder":"//server/projects/x"}'"#);
    assert_eq!(open_in("/home/me/x"), r#"shikisha open_ai_tab <claude|codex|gemini> '{"folder":"/home/me/x"}'"#);
}

/// The board is read from the record again only when the record changed:
/// drawn again with nothing written in between, it is the same; a task added
/// by a command shows at once
#[test]
fn the_board_follows_every_change_to_the_record_and_only_then_reads_it() {
    let mut w = World::new();
    w.ok("lead", "job_open", vec![json!("ship it")]);
    let first = w.o.board(&w.scene);
    assert_eq!(first[0]["tasks"].as_array().unwrap().len(), 0, "{first}");
    let stamp = w.o.store.as_ref().unwrap().stamp();
    assert_eq!(w.o.board(&w.scene), first);
    assert_eq!(w.o.store.as_ref().unwrap().stamp(), stamp, "drawing the board wrote nothing");
    w.ok("lead", "task_add", vec![json!("Build it.")]);
    let after = w.o.board(&w.scene);
    assert_eq!(after[0]["tasks"].as_array().unwrap().len(), 1, "{after}");
}
