use super::*;

pub(super) fn relationship_question_action(action: &Action) -> bool {
    match action {
        Action::Game(value) => {
            value["type"] == "relationshipAction"
                && matches!(value["action"].as_str(), Some("answer" | "close"))
        }
        Action::Ui(UiAction::RelationshipAnswerClick { .. }) => true,
        Action::Ui(UiAction::SetField { field, .. }) => field == "_relationshipAnswer",
        _ => false,
    }
}

pub(super) fn apply_relationship_question_group(
    host: &mut GameHost,
    actions: &mut Actions,
    first: Action,
    question: (u32, u64, u64),
    answered: &mut bool,
) {
    let active = !*answered
        && host.relationship_question_key() == Some(question)
        && !host.loading
        && !host.hidden
        && host.error.is_none()
        && !presentation::sequence_active(&host.ui);
    let previous_row = host.ui.profile["_relationshipAnswer"].as_i64().unwrap_or(0);
    let mut answer = None;
    let mut close = None;
    let mut action = first;
    loop {
        if active {
            match action {
                Action::Game(value) if value["action"] == "close" => close = Some(value),
                Action::Game(value) => {
                    if value["index"].as_u64().is_some_and(|index| index < 3) {
                        answer = Some(value);
                    }
                }
                Action::Ui(UiAction::SetField { field, value }) => {
                    host.ui.profile[&field] = value;
                }
                Action::Ui(UiAction::RelationshipAnswerClick { index, double }) if index < 3 => {
                    let selected = host.ui.profile["_relationshipAnswer"]
                        .as_i64()
                        .unwrap_or(0)
                        .clamp(0, 2) as usize;
                    if double || selected == index {
                        answer = Some(
                            json!({"type":"relationshipAction","action":"answer","index":index}),
                        );
                    } else {
                        host.ui.profile["_relationshipAnswer"] = json!(index);
                    }
                }
                _ => {}
            }
        }
        if !actions.0.front().is_some_and(relationship_question_action) {
            break;
        }
        action = actions.0.pop_front().unwrap();
    }
    // 00438dee..00438f1e samples keys, then rows, and only then increments
    // the question once. A mouse answer replaces a keyboard answer; a mouse
    // selection leaves that answer intact. Never carry this sample into Q2.
    if let Some(mut answer) = answer {
        *answered = true;
        if question.2 == 1
            && let Some(offer) = presentation::relationship_offer_at(host.ui.pointer)
        {
            answer["hoverIndex"] = json!(offer);
        }
        host.send(answer);
        if host.relationship_question_key() == Some(question) {
            return;
        }
        host.discard_next_frame = true;
    } else if active && host.ui.profile["_relationshipAnswer"].as_i64().unwrap_or(0) != previous_row
    {
        host.discard_next_frame = true;
    }
    if let Some(close) = close
        && host.snapshot["pending"]["kind"] == "relationship"
    {
        host.send(close);
        *answered = true;
        host.discard_next_frame = true;
    }
}

pub(super) fn relationship_notice_action(action: &Action) -> bool {
    matches!(action, Action::Game(value) if value["type"] == "relationshipAction"
        && matches!(value["action"].as_str(), Some("advanceNotice" | "close")))
}

pub(super) fn apply_relationship_notice_group(
    host: &mut GameHost,
    actions: &mut Actions,
    first: Action,
    kind: u64,
) {
    let mut action = first;
    let mut advance = None;
    let mut close = None;
    let mut release = None;
    loop {
        if let Action::Game(value) = action {
            if value["action"] == "advanceNotice" {
                release = release.or_else(|| value["index"].as_u64());
                if advance.is_none() || value["exitButtonReleased"] == true {
                    advance = Some(value);
                }
            } else {
                close = Some(value);
            }
        }
        if !actions.0.front().is_some_and(relationship_notice_action) {
            break;
        }
        action = actions.0.pop_front().unwrap();
    }
    if host.relationship_notice_kind() != Some(kind)
        || host.loading
        || host.hidden
        || host.error.is_some()
        || presentation::sequence_active(&host.ui)
    {
        return;
    }
    if let Some(advance) = advance {
        if kind == 2 {
            host.send(advance);
            host.discard_next_frame = true;
            return;
        }
        if advance["exitButtonReleased"] == true {
            close = Some(
                json!({"type":"relationshipAction","action":"close","exitButtonReleased":true}),
            );
        }
        let hover = presentation::relationship_offer_at(host.ui.pointer);
        host.send(json!({"type":"relationshipAction","action":"retryNotice","index":release,"hoverIndex":hover}));
        host.discard_next_frame = true;
    }
    if let Some(close) = close {
        host.send(close);
        host.discard_next_frame = true;
    }
}

pub(super) fn relationship_selection(snapshot: &Value) -> Option<(&'static str, bool)> {
    match snapshot["pending"]["state"]["phase"].as_str() {
        Some("dates") => Some(("selectDate", false)),
        Some("dateConfirm") => Some(("selectDate", true)),
        Some("marriages") => Some(("selectMarriage", false)),
        Some("marriageConfirm") => Some(("selectMarriage", true)),
        _ => None,
    }
}

pub(super) fn relationship_selection_action(action: &Action) -> bool {
    matches!(action, Action::Game(value) if value["type"] == "relationshipAction"
        && matches!(value["action"].as_str(), Some("selectDate" | "selectMarriage" | "confirm" | "reject" | "close")))
}

pub(super) fn apply_relationship_selection_group(
    host: &mut GameHost,
    actions: &mut Actions,
    first: Action,
) {
    let Some((selection, confirming)) = relationship_selection(&host.snapshot) else {
        return;
    };
    let mut action = first;
    let mut close = None;
    let mut confirm = None;
    let mut reject = None;
    let mut select = None;
    loop {
        if let Action::Game(value) = action {
            match value["action"].as_str() {
                Some("confirm") if confirming => confirm = Some(value),
                Some("reject") if confirming => reject = Some(value),
                Some("close") => close = Some(value),
                Some(name) if name == selection => select = Some(value),
                _ => {}
            }
        }
        if !actions.0.front().is_some_and(relationship_selection_action) {
            break;
        }
        action = actions.0.pop_front().unwrap();
    }
    if host.loading
        || host.hidden
        || host.error.is_some()
        || presentation::sequence_active(&host.ui)
    {
        return;
    }
    let house = &host.snapshot["pending"]["state"];
    let candidates = if selection == "selectDate" {
        &house["state"]["contacts"]
    } else {
        &house["marriageCandidates"]
    };
    let select = select.filter(|value| {
        value["index"].as_u64().is_some_and(|slot| {
            let candidate = &candidates[slot as usize];
            candidate.as_u64().is_some() && candidate != &house["selectedPerson"]
        })
    });
    if confirm.is_some() {
        reject = None;
    }
    let finish = confirm.or(close);
    if finish.is_none() && reject.is_none() && select.is_none() {
        return;
    }
    if let Some(reject) = reject {
        host.send(reject);
    }
    if let Some(select) = select {
        host.send(select);
    }
    if let Some(finish) = finish {
        host.send(finish);
    }
    actions
        .0
        .retain(|action| !relationship_selection_action(action));
    host.discard_next_frame = true;
}

pub(super) fn status_page(snapshot: &Value) -> Option<StatusPage> {
    let pending = &snapshot["pending"];
    if pending["kind"] != "status" {
        return None;
    }
    StatusPage::parse(pending["state"]["page"].as_str()?).ok()
}

pub(super) fn status_navigation(snapshot: &Value, action: &Value) -> bool {
    use StatusPage::{CareerHistory, Overview, Skills};
    match (status_page(snapshot), action["action"].as_str()) {
        (Some(Overview), Some("page")) => action["page"]
            .as_str()
            .is_some_and(|page| matches!(StatusPage::parse(page), Ok(Skills | CareerHistory))),
        (Some(Overview | Skills | CareerHistory), Some("close")) => true,
        _ => false,
    }
}
