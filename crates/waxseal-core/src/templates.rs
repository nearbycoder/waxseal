//! Built-in note templates, one per profession. Users can edit any of them (the edited copy is
//! saved in the encrypted library under the same id and wins) or create their own.

use std::sync::OnceLock;

use crate::model::{Template, TemplateSection};

fn section(id: &str, title: &str, instruction: &str) -> TemplateSection {
    TemplateSection { id: id.into(), title: title.into(), instruction: instruction.into() }
}

#[allow(clippy::too_many_arguments)]
fn template(
    id: &str,
    name: &str,
    audience: &str,
    description: &str,
    style: &str,
    header_note: &str,
    sections: Vec<TemplateSection>,
    (action_items, decisions, follow_ups): (bool, bool, bool),
) -> Template {
    Template {
        id: id.into(),
        name: name.into(),
        audience: audience.into(),
        description: description.into(),
        builtin: true,
        style: style.into(),
        header_note: header_note.into(),
        sections,
        action_items,
        decisions,
        follow_ups,
    }
}

static BUILTINS: OnceLock<Vec<Template>> = OnceLock::new();

/// Built-in templates, constructed once and cached for the lifetime of the process.
pub fn builtins() -> &'static [Template] {
    BUILTINS.get_or_init(build_builtins)
}

pub fn builtin() -> Vec<Template> {
    builtins().to_vec()
}

fn build_builtins() -> Vec<Template> {
    vec![
        template(
            "general",
            "General meeting",
            "Anyone",
            "Summary, discussion by topic, decisions, action items and follow-ups.",
            "Clear, neutral meeting notes. Prefer short paragraphs and bullet lists. Attribute statements to speakers when it matters.",
            "",
            vec![
                section(
                    "discussion",
                    "Discussion",
                    "The main topics discussed, in order. One short paragraph or a few bullets per topic, with who raised what.",
                ),
                section("details", "Key details", "Names, numbers, dates, prices and commitments mentioned, as bullets. Leave empty if none."),
            ],
            (true, true, true),
        ),
        template(
            "legal_memo",
            "Legal memo",
            "Attorneys",
            "A file memo: matter and participants, facts as stated, issues, advice given, deadlines, open questions.",
            "Write as an attorney's file memorandum: formal, precise, third person. Attribute every statement of fact or position to the person who made it. Do not add legal analysis, conclusions or citations that were not stated in the conversation. Mark anything uncertain or inaudible as such.",
            "Privileged & confidential — attorney work product",
            vec![
                section(
                    "matter",
                    "Matter and participants",
                    "The client, the matter or case if named, and each participant with their role (client, opposing counsel, witness, colleague).",
                ),
                section(
                    "facts",
                    "Facts as stated",
                    "Relevant facts in the order they came up, each attributed to who stated it. Keep facts separate from opinions and characterisations.",
                ),
                section("issues", "Issues", "Legal or practical issues raised or plainly implied by the discussion. Do not resolve them."),
                section(
                    "advice",
                    "Advice and positions",
                    "Advice given, options discussed and positions taken, attributed to the speaker, including any caveats they stated.",
                ),
                section(
                    "deadlines",
                    "Dates and deadlines",
                    "Every date, deadline, hearing, filing or limitation period mentioned, with what it applies to. Leave empty if none.",
                ),
                section("open_questions", "Open questions", "Information still needed and questions left unanswered."),
            ],
            (true, true, true),
        ),
        template(
            "soap",
            "Progress note (SOAP)",
            "Therapists and clinicians",
            "Subjective, Objective, Assessment and Plan, in clinical language.",
            "Write a clinical progress note in professional, objective language. Refer to the client as \"the client\" and never invent names, diagnoses or scores. Record only what was said or observed in the session; do not add clinical judgments the clinician did not state. Note any discussion of risk or safety exactly. Write \"Not discussed.\" for a section the session did not cover.",
            "Confidential clinical record",
            vec![
                section(
                    "subjective",
                    "Subjective",
                    "The client's reported concerns, mood, symptoms, functioning and events since the last session, in the client's own words where useful.",
                ),
                section(
                    "objective",
                    "Objective",
                    "The clinician's stated observations: affect, appearance, behaviour, engagement, and any measures or scores mentioned.",
                ),
                section(
                    "assessment",
                    "Assessment",
                    "The clinician's stated impressions, progress toward treatment goals, and any risk factors or safety concerns discussed.",
                ),
                section(
                    "plan",
                    "Plan",
                    "Interventions used, between-session tasks, referrals, changes to the treatment plan, and the timing of the next session.",
                ),
            ],
            (true, false, true),
        ),
        template(
            "dap",
            "Progress note (DAP)",
            "Therapists and clinicians",
            "Data, Assessment and Plan, in clinical language.",
            "Write a clinical progress note in professional, objective language. Refer to the client as \"the client\" and never invent names, diagnoses or scores. Record only what was said or observed in the session. Note any discussion of risk or safety exactly. Write \"Not discussed.\" for a section the session did not cover.",
            "Confidential clinical record",
            vec![
                section("data", "Data", "What the client reported and what the clinician observed: concerns, mood, symptoms, events, affect and engagement."),
                section(
                    "assessment",
                    "Assessment",
                    "The clinician's stated impressions, progress toward goals, and any risk factors or safety concerns discussed.",
                ),
                section("plan", "Plan", "Interventions, between-session tasks, referrals, plan changes and the next session."),
            ],
            (true, false, true),
        ),
        template(
            "consulting",
            "Consulting recap",
            "Consultants",
            "Client context, findings, recommendations, risks and next steps — ready to send.",
            "Crisp, client-ready business prose. Lead with what matters to the client. Use bullets for findings and recommendations. Attribute recommendations to who made them and note the client's reaction.",
            "",
            vec![
                section("context", "Context and objectives", "The client, attendees and what this meeting set out to achieve."),
                section("findings", "Findings", "Key findings, data points and insights discussed."),
                section("recommendations", "Recommendations", "Recommendations made, by whom, the rationale given, and how the client responded."),
                section("risks", "Risks and constraints", "Risks, constraints, dependencies and concerns raised."),
            ],
            (true, true, true),
        ),
        template(
            "sales_call",
            "Sales call",
            "Sales and business development",
            "Prospect, needs, qualification, objections and next steps for your CRM.",
            "Factual, CRM-ready notes. Attribute statements to the prospect or to the seller. Mark unknowns explicitly instead of guessing.",
            "",
            vec![
                section("prospect", "Prospect", "Company, attendees and their roles, and the prospect's current situation or tools."),
                section("needs", "Needs and pain points", "Problems and goals the prospect described, in their words where useful."),
                section(
                    "qualification",
                    "Budget, authority, need, timeline",
                    "What was learned about budget, decision makers, urgency and timeline. Write \"Unknown\" for anything not covered.",
                ),
                section("objections", "Objections", "Concerns or objections raised and how they were answered."),
                section("alternatives", "Alternatives considered", "Other options or vendors the prospect mentioned. Leave empty if none."),
            ],
            (true, true, true),
        ),
        template(
            "interview",
            "Interview",
            "Journalists and researchers",
            "Subject, key points, exact quotes with timestamps, and claims to verify.",
            "Accuracy matters more than brevity. Quotes must be copied exactly from the transcript with their [mm:ss] timestamp; never paraphrase inside quotation marks. Note anything the subject said was off the record or on background, and do not quote it.",
            "",
            vec![
                section("subject", "Subject", "Who was interviewed, their role or expertise, and the topic."),
                section("key_points", "Key points", "The subject's main points, in the order made."),
                section("quotes", "Quotes", "The most useful verbatim quotes as bullets: \"exact words\" — [mm:ss]."),
                section("to_verify", "Claims to verify", "Factual claims worth checking, with who made them."),
            ],
            (true, false, true),
        ),
        template(
            "advisor_review",
            "Client review",
            "Financial advisors",
            "A file note of a client review: situation, recommendations, client instructions, disclosures.",
            "A factual file note suitable for a client record. Attribute recommendations to the advisor and instructions to the client. Do not add advice, figures or suitability judgments that were not stated.",
            "Confidential client record",
            vec![
                section("client", "Client and purpose", "The client, other attendees and the purpose of the meeting."),
                section(
                    "situation",
                    "Situation and changes",
                    "The client's circumstances and any changes since the last review — goals, income, family, time horizon, risk tolerance — as stated.",
                ),
                section("recommendations", "Recommendations", "Recommendations discussed and the rationale given."),
                section("instructions", "Client instructions", "Decisions, approvals or instructions the client gave."),
                section("disclosures", "Risks, fees and disclosures", "Risks, costs, fees and disclosures discussed. Leave empty if none."),
            ],
            (true, true, true),
        ),
        template(
            "lecture",
            "Lecture",
            "Students and lifelong learners",
            "Topic, key concepts with definitions, examples, questions and points to review.",
            "Study notes: clear, structured, faithful to the lecturer's explanations. Define terms the way the lecturer did.",
            "",
            vec![
                section("topic", "Topic", "The subject of the lecture and who gave it."),
                section("concepts", "Key concepts", "Each key concept as a bullet with a one- or two-sentence explanation."),
                section("examples", "Examples", "Examples, cases or demonstrations used."),
                section("questions", "Questions and answers", "Questions asked and the answers given."),
                section("review", "To review", "Points worth reviewing or reading up on later."),
            ],
            (true, false, true),
        ),
    ]
}

/// The template with `id`: a user's saved version first, then the built-in.
pub fn find<'a>(user: &'a [Template], builtins: &'a [Template], id: &str) -> Option<&'a Template> {
    user.iter().find(|t| t.id == id).or_else(|| builtins.iter().find(|t| t.id == id))
}

/// All templates to offer as borrowed references, user versions replacing built-ins with the
/// same id, built-ins first — avoids deep-cloning every template on UI frames.
pub fn all_refs<'a>(user: &'a [Template]) -> Vec<&'a Template> {
    let base = builtins();
    let mut out: Vec<&'a Template> = Vec::with_capacity(base.len() + user.len());
    for b in base {
        out.push(user.iter().find(|u| u.id == b.id).unwrap_or(b));
    }
    for u in user {
        if !base.iter().any(|b| b.id == u.id) {
            out.push(u);
        }
    }
    out
}

/// All templates to offer, user versions replacing built-ins with the same id, built-ins first.
pub fn all(user: &[Template]) -> Vec<Template> {
    all_refs(user).into_iter().cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_are_valid() {
        let all = builtin();
        let mut ids = std::collections::HashSet::new();
        for t in &all {
            assert!(ids.insert(t.id.clone()), "duplicate template id {}", t.id);
            let mut normalized = t.clone();
            normalized.normalize();
            assert_eq!(&normalized, t, "section ids of {} are already normal", t.id);
            assert!(!t.sections.is_empty());
        }
        for id in ["general", "legal_memo", "soap", "dap", "consulting", "sales_call", "interview", "lecture", "advisor_review"] {
            assert!(ids.contains(id), "missing {id}");
        }
    }

    #[test]
    fn user_versions_win() {
        let mut edited = builtin().into_iter().find(|t| t.id == "soap").unwrap();
        edited.name = "SOAP (mine)".into();
        let custom = Template { id: "u_1".into(), name: "Board".into(), builtin: false, ..edited.clone() };
        let user = vec![edited.clone(), custom.clone()];
        let list = all(&user);
        assert_eq!(list.iter().find(|t| t.id == "soap").unwrap().name, "SOAP (mine)");
        assert_eq!(list.last().unwrap().id, "u_1");
        assert_eq!(find(&user, &builtin(), "soap").unwrap().name, "SOAP (mine)");
    }
}
