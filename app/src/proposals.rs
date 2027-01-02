//! The proposals under a reply (assistant.md#proposals): Apply, which makes
//! their tasks, and ×, which drops one. Whether one is applied isn't kept:
//! the vault has its task, or not.

use av_utils::error::{Error, Result};
use av_utils::id::Id;
use av_vault::document::Document;
use av_vault::envelope::{Proposal, Roles};
use av_vault::shared::Classification;
use av_vault::vault::{NewEntity, SaveOutcome};
use serde::Deserialize;

use crate::ai::policy;
use crate::app::App;
use crate::protocol::Req;
use crate::texts::Text;
use crate::{chat, edits};

// ----------------------------------------------------------------------------
/// `apply_proposals`' args.
#[derive(Deserialize)]
pub(crate) struct ApplyRequest {
    conversation: Id,
    proposals: Vec<Id>,
}

// ----------------------------------------------------------------------------
/// `drop_proposal`'s args.
#[derive(Deserialize)]
pub(crate) struct DropRequest {
    conversation: Id,
    proposal: Id,
}

// ----------------------------------------------------------------------------
/// `apply_proposals {conversation, proposals}`: make their tasks, one step to
/// undo. A failure stops there: what was made stays made, and its step is
/// what it wrote. Refused while the vault is indexed: the task of one applied
/// already, or what the conversation is linked to, may not be read yet.
pub fn apply_proposals(app: &mut App, req: Req, request: ApplyRequest) {
    let tasks = match tasks_of(app, &request) {
        Ok(tasks) => tasks,
        Err(e) => return req.fail(e, Text::new("proposal.gone")),
    };
    let Some(first) = tasks.first() else {
        let arg = "proposals".to_string();
        return req.err(Error::InvalidArgument { arg });
    };
    let step = Text::new("undo.apply_proposals")
        .arg("n", tasks.len())
        .arg("title", first.title.clone());
    let now = app.now();
    let mut files = Vec::new();
    // An edit each: the page is sent one new entity per edit.
    let made = tasks.into_iter().try_for_each(|task| {
        app.edit(|index, changes| {
            let made = index.create_new(task, now, changes);
            files.append(&mut changes.files);
            made
        })
        .map(|_| ())
    });
    app.keep_step(&req, step, files);
    edits::answer(app, req, made.map(|()| SaveOutcome::Saved), None);
}

// ----------------------------------------------------------------------------
/// The tasks of the proposals asked for, about what the conversation is
/// linked to; `NotFound` if one of them is gone.
fn tasks_of(app: &App, request: &ApplyRequest) -> Result<Vec<NewEntity>> {
    let (doc, conversation) = chat::conversation_of(app, &request.conversation)?;
    let index = app.vault.index();
    let about: Vec<&Document> = (doc.linked_to().iter())
        .filter_map(|id| index.get(id))
        .collect();
    let default = app.settings.classification();
    let proposal = |id: &Id| conversation.proposal(*id).ok_or(Error::NotFound);
    (request.proposals.iter())
        .map(|id| proposal(id).map(|proposal| task_of(proposal, &about, &default)))
        .collect()
}

// ----------------------------------------------------------------------------
/// `proposal`'s task: linked to all of `about` and in their topics as they
/// are now, and no more open to a model than any of them, the reason as its
/// text. If none has a classification of its own, the task gets none.
fn task_of(proposal: &Proposal, about: &[&Document], default: &Classification) -> NewEntity {
    let own = |doc: &&Document| doc.envelope().is_some_and(|e| e.classification.is_some());
    let classes = about.iter().map(|doc| policy::class_of(doc, default));
    let classification = classes.reduce(Classification::stricter);
    let mut topics: Vec<Id> = Vec::new();
    for topic in about.iter().flat_map(|doc| doc.topics()) {
        if !topics.contains(topic) {
            topics.push(*topic);
        }
    }
    NewEntity {
        id: Some(proposal.id),
        roles: Roles {
            task: Some(proposal.task.clone()),
            ..Default::default()
        },
        title: proposal.title.clone(),
        topics,
        linked_to: about.iter().map(|doc| doc.id()).collect(),
        content: proposal.why.clone().unwrap_or_default(),
        classification: classification.filter(|_| about.iter().any(own)),
        ..Default::default()
    }
}

// ----------------------------------------------------------------------------
/// `drop_proposal {conversation, proposal}`: take it out of its reply; no
/// step to undo, as nothing in a conversation is. Answered after the
/// `conversation` event, also when it is gone already.
pub fn drop_proposal(app: &mut App, req: Req, request: DropRequest) {
    let id = request.conversation;
    let mut conversation = match chat::conversation_of(app, &id) {
        Ok((_, conversation)) => conversation.clone(),
        Err(e) => return req.err(e),
    };
    conversation.drop_proposal(request.proposal);
    if let Err(e) = chat::save(app, id, conversation) {
        return req.save_failed(e, Text::new("save.conversation"));
    }
    chat::post_conversation(app, id);
    req.ok(());
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::testing::{Harness, parse, reply, shape, undoes};

    const MAIL: &str = "01a0e1cc-a24c-7490-82fe-e75669985b51";
    const FLAT: &str = "01a0e1cc-a24c-7490-82fe-e75669985b52";
    const CHAT: &str = "01a0e1cc-a24c-7490-82fe-e75669985b53";
    const POINTS: &str = "01a0e1cc-a24c-7490-82fe-e75669985b54";
    const PAY: &str = "01a0e1cc-a24c-7490-82fe-e75669985b55";
    const CALL: &str = "01a0e1cc-a24c-7490-82fe-e75669985b56";

    // ------------------------------------------------------------------------
    /// A vault with a mail in a topic, for models on this PC only, and the
    /// conversation about it, its reply with two proposals.
    fn with_proposals(name: &str) -> Harness {
        let mail = format!(
            "---\ntitle: Invoice\ntopics: {FLAT}\nemail: {{}}\navelor:\n  id: {MAIL}\n  classification: local\n---\nPlease pay by Friday.\n"
        );
        let flat = format!("---\ntitle: Flat\ntopic: {{}}\navelor:\n  id: {FLAT}\n---\n");
        let chat = format!(
            "title: Email analysis\nlinked-to: {MAIL}\nconversation:\n  messages:\n  - id: {POINTS}\n    model: m\n    content: Check the amount.\n    proposals:\n    - id: {PAY}\n      title: Pay the invoice\n      why: Please pay by Friday.\n      task:\n        status: todo\n        due: 2026-11-20\n    - id: {CALL}\n      title: Call them\n      task:\n        status: todo\n  active: {POINTS}\nvia: ai\navelor:\n  id: {CHAT}\n"
        );
        let files = [
            ("Email/invoice.md", mail),
            ("Topics/flat.md", flat),
            ("Conversations/analysis.cvn.yaml", chat),
        ];
        Harness::with_vault(name, &files)
    }

    // ------------------------------------------------------------------------
    fn both() -> Value {
        json!({ "conversation": CHAT, "proposals": [PAY, CALL] })
    }

    // ------------------------------------------------------------------------
    /// The task files' texts, by name.
    fn tasks(h: &Harness) -> Vec<String> {
        let files = h.files().into_iter();
        let tasks = files.filter(|(path, _)| path.starts_with("Tasks"));
        tasks.map(|(_, text)| text).collect()
    }

    // ------------------------------------------------------------------------
    #[test]
    fn apply_makes_the_tasks_as_one_step() {
        let mut h = with_proposals("proposals-apply");
        let sent = undoes(&mut h, "apply_proposals", both());
        assert_eq!(shape(&sent), ["entity", "entity", "reply"]);
        assert_eq!(sent[0]["data"]["id"], PAY);
        let tasks = tasks(&h);
        assert_eq!(tasks.len(), 2);
        let pay = tasks.iter().find(|text| text.contains(PAY)).unwrap();
        for line in [
            "title: Pay the invoice",
            "due: 2026-11-20",
            &format!("linked-to: {MAIL}"),
            &format!("topics: {FLAT}"),
            "classification: local",
            "\nPlease pay by Friday.\n",
        ] {
            assert!(pay.contains(line), "{line} in {pay}");
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_task_is_linked_to_all_a_conversation_is_about_and_as_closed_as_the_strictest() {
        let mut h = with_proposals("proposals-several");
        let lease = json!({
            "roles": { "document": {} }, "title": "Lease", "classification": "sealed",
        });
        let lease = reply(&h.call("create_entity", lease))["ok"]["id"].clone();
        h.edit(CHAT, json!({ "link": { "add": lease } }));
        h.call(
            "apply_proposals",
            json!({ "conversation": CHAT, "proposals": [PAY] }),
        );
        let task = &tasks(&h)[0];
        let links = format!("linked-to:\n- {MAIL}\n- {}\n", lease.as_str().unwrap());
        for line in [
            &*links,
            &format!("topics: {FLAT}"),
            "classification: sealed",
        ] {
            assert!(task.contains(line), "{line} in {task}");
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_applied_proposal_isnt_applied_again() {
        let mut h = with_proposals("proposals-twice");
        let pay = json!({ "conversation": CHAT, "proposals": [PAY] });
        h.call("apply_proposals", pay.clone());
        let before = h.files();
        let sent = h.call("apply_proposals", pay);
        assert_eq!(reply(&sent)["err"]["code"], "invalid_argument");
        assert_eq!(h.files(), before);
        // What a failure leaves is applied without the one already there.
        h.call(
            "apply_proposals",
            json!({ "conversation": CHAT, "proposals": [CALL] }),
        );
        assert_eq!(tasks(&h).len(), 2);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn nothing_is_applied_until_the_vault_is_read() {
        let mut h = with_proposals("proposals-reading");
        h.call("apply_proposals", both());
        let before = h.files();
        let root = h.vault();
        crate::vaults::switch_to(&mut h.app, root);
        assert!(h.app.indexing());
        let request = json!({ "id": 7, "cmd": "apply_proposals", "args": both() });
        h.app.on_web_message(request.to_string());
        h.wait_indexed();
        let sent = parse(&h.take());
        let refused = sent.iter().find(|m| m["re"] == 7).unwrap();
        assert_eq!(refused["err"]["text"]["key"], "vault.being_read");
        assert_eq!(h.files(), before);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn apply_is_undone_after_the_conversation_went_on() {
        let mut h = with_proposals("proposals-undo-later");
        h.call("apply_proposals", both());
        h.call(
            "drop_proposal",
            json!({ "conversation": CHAT, "proposal": CALL }),
        );
        let sent = h.call("undo", json!({}));
        assert_eq!(reply(&sent)["ok"], true);
        assert!(tasks(&h).is_empty());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_dropped_proposal_is_gone_and_no_step() {
        let mut h = with_proposals("proposals-drop");
        let args = json!({ "conversation": CHAT, "proposal": PAY });
        let sent = h.call("drop_proposal", args);
        assert_eq!(shape(&sent), ["entity", "conversation", "reply"]);
        let left = &sent[1]["data"]["messages"][0]["proposals"];
        assert_eq!(left.as_array().unwrap().len(), 1);
        assert_eq!(left[0]["id"], CALL);
        let sent = h.call("undo", json!({}));
        assert_eq!(reply(&sent)["ok"], false);

        let sent = h.call("apply_proposals", both());
        assert_eq!(reply(&sent)["err"]["code"], "not_found");
        assert!(tasks(&h).is_empty(), "nothing is made if one is gone");
    }
}
