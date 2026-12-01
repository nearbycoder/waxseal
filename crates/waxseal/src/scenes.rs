//! Headless scenes: named states for `--snap`, `--tree` and the UI tests, built on a fixed
//! clock and a fictional library (no real people or matters).

use chrono::{DateTime, Duration, TimeZone, Utc};
use rune::TextEdit;
use waxseal_core::license::{Entitlement, TrialClock};
use waxseal_core::model::*;
use waxseal_core::search::Index;
use waxseal_core::templates;
use waxseal_core::update::Manifest;
use waxseal_core::vault::Protection;

use crate::state::*;

pub fn fixed_now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 2, 16, 30, 0).unwrap()
}

fn seg(id: u32, speaker: &str, start_s: u64, end_s: u64, text: &str) -> Segment {
    Segment { id, speaker: speaker.into(), start_ms: start_s * 1000, end_ms: end_s * 1000, text: text.into(), edited: false }
}

#[allow(clippy::too_many_arguments)]
fn call(id: &str, title: &str, template: &str, at: DateTime<Utc>, minutes: u64, me: &str, them: &str, app: Option<&str>) -> Meeting {
    let mut m = Meeting::new(title, MeetingSource::Recorded { app: app.map(str::to_owned), mic: true, system: true }, template, at);
    m.id = id.into();
    m.duration_ms = minutes * 60_000;
    m.language = Some("en".into());
    m.status = MeetingStatus::Ready;
    m.speakers =
        vec![Speaker { id: "me".into(), label: me.into(), channel: Channel::Me }, Speaker { id: "them".into(), label: them.into(), channel: Channel::Them }];
    m.audio = AudioState::Stored { sample_rate: 16_000, channels: 2, duration_ms: minutes * 60_000 };
    m
}

fn section(id: &str, title: &str, body: &str) -> NoteSection {
    NoteSection { id: id.into(), title: title.into(), body: body.into() }
}

fn item(task: &str, owner: Option<&str>, due: Option<&str>, done: bool) -> ActionItem {
    ActionItem { task: task.into(), owner: owner.map(str::to_owned), due: due.map(str::to_owned), done }
}

pub fn library(now: DateTime<Utc>) -> Vec<Meeting> {
    let mut out = Vec::new();

    let mut a = call("m_DEMO000000000001", "Rivera v. Northwind — intake call", "legal_memo", now - Duration::hours(2), 38, "Me", "Ms. Rivera", Some("Zoom"));
    a.segments = vec![
        seg(
            0,
            "me",
            2,
            9,
            "Thanks for making the time today. Before we start, I'm recording this call for my notes. It stays on my computer. Is that all right?",
        ),
        seg(1, "them", 10, 13, "Yes, that's fine."),
        seg(2, "me", 14, 22, "Good. Walk me through the contract with Northwind, from the beginning."),
        seg(
            3,
            "them",
            23,
            47,
            "We signed on the third of March. They were to deliver the first shipment of the custom fixtures by the first of May. It arrived on the twelfth of June — six weeks late — and we'd already committed to two store openings.",
        ),
        seg(4, "me", 48, 56, "Do you have the delivery schedule in writing, beyond the contract itself?"),
        seg(
            5,
            "them",
            57,
            80,
            "Their project manager confirmed the May date twice by email, in March and again in April. I've kept everything. The contract has a late-delivery penalty of half a percent per day, capped at ten percent.",
        ),
        seg(
            6,
            "me",
            81,
            98,
            "That cap matters. On a contract of four hundred and twenty thousand, ten percent is forty-two thousand. Were there other losses — the store openings?",
        ),
        seg(
            7,
            "them",
            99,
            126,
            "We had to delay the Denver opening by three weeks. Staff were already hired. I'd estimate at least ninety thousand in wages and lost sales, and I can document most of it.",
        ),
        seg(
            8,
            "me",
            127,
            151,
            "Then we'll look at whether the penalty clause limits your recovery, or whether those losses are recoverable separately. I'll need the contract, the emails, and your figures for Denver.",
        ),
        seg(9, "them", 152, 160, "I can send all of that by Friday."),
        seg(10, "me", 161, 176, "Perfect. One more thing — has Northwind offered anything, or said why it was late?"),
        seg(11, "them", 177, 196, "Their account manager blamed a supplier and offered a five percent credit on the next order. We haven't answered."),
        seg(12, "me", 197, 210, "Don't respond yet. Let's review everything first. I'll send an engagement letter today."),
    ];
    a.notes = Some(Notes {
        template_id: "legal_memo".into(),
        generated_at: now - Duration::minutes(95),
        model: Some("Qwen3 4B Instruct".into()),
        summary: "Intake call with Ms. Rivera about Northwind's six-week late delivery under a March 3 fixtures contract. The contract's late-delivery penalty (0.5% per day, capped at 10%) may limit recovery; Ms. Rivera estimates at least $90,000 in further losses from a delayed Denver opening. Northwind has offered a 5% credit, which she has not answered.".into(),
        sections: vec![
            section("matter", "Matter and participants", "Prospective client **Ms. Rivera** (purchaser) regarding a supply contract with **Northwind** (custom fixtures). Participants: Me (counsel), Ms. Rivera."),
            section("facts", "Facts as stated", "- Contract signed **3 March**; first shipment due **1 May** (Ms. Rivera).\n- Shipment arrived **12 June**, six weeks late (Ms. Rivera).\n- Northwind's project manager confirmed the May date by email in March and April (Ms. Rivera).\n- Late-delivery penalty: 0.5% per day, capped at 10% (Ms. Rivera).\n- Contract value about $420,000; 10% cap ≈ $42,000 (Me).\n- Denver opening delayed three weeks; estimated $90,000+ in wages and lost sales (Ms. Rivera).\n- Northwind cited a supplier problem and offered a 5% credit on the next order (Ms. Rivera)."),
            section("issues", "Issues", "- Whether the penalty clause is the exclusive remedy or caps recoverable damages.\n- Whether consequential losses from the Denver delay are recoverable separately."),
            section("advice", "Advice and positions", "- Do not respond to Northwind's credit offer until documents are reviewed (Me).\n- Engagement letter to follow today (Me)."),
            section("deadlines", "Dates and deadlines", "- Documents from Ms. Rivera by **Friday**."),
            section("open_questions", "Open questions", "- Exact contract terms on remedies and limitation of liability.\n- Documentation supporting the $90,000 estimate."),
        ],
        action_items: vec![
            item("Send engagement letter", Some("Me"), Some("Today"), true),
            item("Send contract, March and April emails, and Denver figures", Some("Ms. Rivera"), Some("Friday"), false),
            item("Review penalty clause against consequential-loss recovery", Some("Me"), None, false),
        ],
        decisions: vec!["Hold any reply to Northwind until documents are reviewed.".into()],
        follow_ups: vec!["Confirm whether the contract has a limitation-of-liability clause.".into()],
    });
    out.push(a);

    let mut b = call("m_DEMO000000000002", "Client check-in — J. (session 7)", "soap", now - Duration::hours(5), 50, "Me", "Client", None);
    b.speakers[1].label = "Client".into();
    b.segments = vec![
        seg(0, "me", 3, 8, "How have the past two weeks been?"),
        seg(
            1,
            "them",
            9,
            31,
            "Better than the last stretch. I've been sleeping six hours most nights instead of four. Work is still a lot, but I did the breathing exercise before the review meeting and it helped.",
        ),
        seg(2, "me", 32, 40, "That's real progress. What happened during the review?"),
        seg(
            3,
            "them",
            41,
            66,
            "I noticed my chest tightening when my manager brought up the deadline. I took a pause, like we practised, and answered instead of freezing.",
        ),
    ];
    b.notes = Some(Notes {
        template_id: "soap".into(),
        generated_at: now - Duration::hours(4),
        model: Some("Qwen3 4B Instruct".into()),
        summary: "Seventh session. The client reports improved sleep and successful use of a breathing technique during a stressful work review.".into(),
        sections: vec![
            section(
                "subjective",
                "Subjective",
                "The client reports sleeping about six hours most nights (previously four). Work stress persists. Used the breathing exercise before a review meeting and found it helpful; noticed chest tightness when a deadline was raised, paused, and responded.",
            ),
            section("objective", "Objective", "Not discussed."),
            section(
                "assessment",
                "Assessment",
                "Progress toward the goal of managing acute work-related anxiety; the client is applying in-session skills independently.",
            ),
            section(
                "plan",
                "Plan",
                "Continue breathing practice before known stressors; begin cognitive restructuring for deadline-related thoughts next session.",
            ),
        ],
        action_items: vec![item("Practise the breathing exercise before stressful meetings", Some("Client"), None, false)],
        decisions: vec![],
        follow_ups: vec!["Review sleep log next session.".into()],
    });
    out.push(b);

    let mut c = call(
        "m_DEMO000000000003",
        "Acme — Q4 operating review",
        "consulting",
        now - Duration::days(1) - Duration::hours(3),
        62,
        "Me",
        "Acme team",
        Some("Microsoft Teams"),
    );
    c.segments = vec![
        seg(
            0,
            "them",
            5,
            24,
            "Margins slipped two points in the quarter, mostly freight. We switched carriers in September and the new rates kicked in faster than we expected.",
        ),
        seg(1, "me", 25, 47, "Freight is fixable. The bigger question is the returns rate in the West region — it's nearly double the others. Do we know why?"),
        seg(2, "them", 48, 63, "Not yet. Our guess is the new packaging, but we haven't checked it against the damage reports."),
    ];
    c.notes = Some(Notes {
        template_id: "consulting".into(),
        generated_at: now - Duration::days(1),
        model: Some("Qwen3 4B Instruct".into()),
        summary: "Margins fell two points on freight after a September carrier switch. West-region returns are nearly double other regions; the packaging change is suspected but unverified.".into(),
        sections: vec![
            section("context", "Context and objectives", "Quarterly operating review with the Acme team."),
            section("findings", "Findings", "- Margin down 2 points, mainly freight.\n- West returns ~2× other regions."),
            section("recommendations", "Recommendations", "- Renegotiate carrier rates (Me).\n- Correlate returns with packaging and damage reports (Me)."),
            section("risks", "Risks and constraints", "- Packaging hypothesis is unverified."),
        ],
        action_items: vec![item("Pull West-region damage reports since September", Some("Acme team"), Some("Next Tuesday"), false)],
        decisions: vec!["Prioritise the returns analysis over freight.".into()],
        follow_ups: vec![],
    });
    out.push(c);

    let mut d = call(
        "m_DEMO000000000004",
        "Interview — Dr. Lena Ortiz on groundwater",
        "interview",
        now - Duration::days(3),
        44,
        "Me",
        "Dr. Ortiz",
        Some("a browser call"),
    );
    d.segments = vec![
        seg(0, "me", 4, 9, "Let's start with the basin itself. How much has it dropped?"),
        seg(
            1,
            "them",
            10,
            31,
            "In the last decade the aquifer has fallen about twelve metres in the eastern wells. What worries me is that recharge in wet years isn't catching up anymore.",
        ),
    ];
    out.push(d);

    let mut e = call("m_DEMO000000000005", "Portfolio review — the Okafors", "advisor_review", now - Duration::days(6), 55, "Me", "Mr. & Mrs. Okafor", None);
    e.segments =
        vec![seg(0, "them", 6, 20, "We'd like to start helping with our daughter's tuition next autumn, so we need some of this to be less volatile.")];
    out.push(e);

    let mut f =
        Meeting::new("Contracts II — consideration", MeetingSource::Recorded { app: None, mic: true, system: false }, "lecture", now - Duration::days(12));
    f.id = "m_DEMO000000000006".into();
    f.duration_ms = 71 * 60_000;
    f.status = MeetingStatus::Ready;
    f.language = Some("en".into());
    f.speakers = vec![Speaker { id: "room".into(), label: "Lecturer".into(), channel: Channel::Room }];
    f.segments = vec![seg(
        0,
        "room",
        12,
        40,
        "Consideration is the price paid for the other side's promise. It need not be adequate, but it must be sufficient — something the law recognises as having value.",
    )];
    out.push(f);
    out
}

/// The default headless state: a populated, licensed-trial library.
pub fn fixture(s: &mut App) {
    let now = fixed_now();
    s.frozen_now = true;
    s.now = now;
    s.phase = Phase::Ready;
    s.protection = Some(Protection::Keychain);
    s.meetings = library(now);
    if let Ok(mut i) = s.index.write() {
        *i = Index::build(&s.meetings);
    }
    s.selected = Some("m_DEMO000000000001".into());
    s.tab = Tab::Notes;
    s.stt_model = ModelState::Ready;
    s.llm_model = ModelState::Ready;
    s.trial = TrialClock { started_at: (now - Duration::days(3)).timestamp(), last_seen_at: now.timestamp() };
    s.refresh_entitlement();
    s.devices = vec!["MacBook Pro Microphone".into(), "Studio Display Microphone".into()];
    s.backends.insert("speech", "Metal".into());
    s.backends.insert("notes", "Metal".into());
    s.library_bytes = 412_000_000;
    s.prefs.onboarded = true;
}

fn recording(s: &mut App) {
    let now = fixed_now();
    let mut m = Meeting::new(
        "Northwind — settlement call",
        MeetingSource::Recorded { app: Some("Zoom".into()), mic: true, system: true },
        "legal_memo",
        now - Duration::seconds(754),
    );
    m.id = "m_DEMO000000000009".into();
    m.speakers[1].label = "Mr. Chen (Northwind)".into();
    m.segments = vec![
        seg(0, "me", 610, 622, "We've reviewed the delivery emails. Your own project manager confirmed the first of May twice."),
        seg(1, "them", 623, 641, "We don't dispute the dates. We do think the penalty cap in section nine settles what's owed."),
        seg(2, "me", 642, 660, "Section nine caps the penalty. It says nothing about the losses from the Denver opening, and those are documented."),
        seg(3, "them", 661, 680, "I'll need to take that back to our side. Can you send the figures you're relying on?"),
        seg(4, "me", 681, 690, "By the end of the week."),
    ];
    m.status = MeetingStatus::Recording;
    let id = m.id.clone();
    s.meetings.insert(0, m);
    s.selected = Some(id.clone());
    s.tab = Tab::Transcript;
    s.recording = Some(Recording {
        meeting_id: id,
        started: now - Duration::seconds(754),
        elapsed_ms: 754_000,
        mic: SourceUi::Live("MacBook Pro Microphone".into()),
        system: SourceUi::Live("MacBook Pro Speakers".into()),
        mic_level: rune::Live::new(meter_offset(0.42)),
        system_level: rune::Live::new(meter_offset(0.68)),
        pending_chunks: 1,
        stopping: false,
    });
}

fn onboarding(step: OnboardingStep) -> impl Fn(&mut App) {
    move |s: &mut App| {
        s.phase = Phase::Onboarding(step);
        s.meetings.clear();
        s.selected = None;
    }
}

#[allow(clippy::type_complexity)]
pub static SCENES: &[(&str, fn(&mut App))] = &[
    ("library", |s| fixture(s)),
    ("transcript", |s| {
        fixture(s);
        s.tab = Tab::Transcript;
    }),
    ("details", |s| {
        fixture(s);
        s.tab = Tab::Details;
    }),
    ("therapy", |s| {
        fixture(s);
        s.selected = Some("m_DEMO000000000002".into());
    }),
    ("recording", |s| {
        fixture(s);
        recording(s);
    }),
    ("consent", |s| {
        fixture(s);
        crate::actions::request_record(s, Some("Zoom".into()));
        if let Some(c) = s.consent.as_mut() {
            c.title = TextEdit::new("Zoom call — 2 Dec, 16:30");
            c.template_id = "legal_memo".into();
        }
    }),
    ("consent-confirmed", |s| {
        fixture(s);
        crate::actions::request_record(s, Some("Zoom".into()));
        if let Some(c) = s.consent.as_mut() {
            c.confirmed = true;
        }
    }),
    ("search", |s| {
        fixture(s);
        s.search = TextEdit::new("contract");
        s.hits = s.index.read().map(|i| i.search("contract", 50)).unwrap_or_default();
    }),
    ("summarizing", |s| {
        fixture(s);
        if let Some(m) = s.meetings.iter_mut().find(|m| m.id == "m_DEMO000000000004") {
            m.status = MeetingStatus::Summarizing;
        }
        s.selected = Some("m_DEMO000000000004".into());
        s.jobs.insert("m_DEMO000000000004".into(), Job::Summarizing { stage: "Reading part 2 of 3".into(), fraction: 0.48 });
    }),
    ("export-menu", |s| {
        fixture(s);
        s.export_menu = true;
    }),
    ("empty", |s| {
        fixture(s);
        s.meetings.clear();
        s.selected = None;
    }),
    ("detected", |s| {
        fixture(s);
        s.detected = Some("Zoom".into());
    }),
    ("update", |s| {
        fixture(s);
        s.update = Some(Manifest {
            version: "1.0.1".into(),
            date: "2026-12-15".into(),
            notes: "Fixes.".into(),
            page: "https://nearbycoder.github.io/waxseal-site/#download".into(),
            assets: Default::default(),
            prerelease: true,
        });
    }),
    ("trial-ending", |s| {
        fixture(s);
        let now = fixed_now();
        s.trial = TrialClock { started_at: (now - Duration::days(12) - Duration::hours(2)).timestamp(), last_seen_at: now.timestamp() };
        s.refresh_entitlement();
    }),
    ("trial-expired", |s| {
        fixture(s);
        let now = fixed_now();
        s.trial = TrialClock { started_at: (now - Duration::days(20)).timestamp(), last_seen_at: now.timestamp() };
        s.refresh_entitlement();
    }),
    ("trial-expired-record", |s| {
        fixture(s);
        let now = fixed_now();
        s.trial = TrialClock { started_at: (now - Duration::days(20)).timestamp(), last_seen_at: now.timestamp() };
        s.refresh_entitlement();
        crate::actions::request_record(s, None);
    }),
    ("license", |s| {
        fixture(s);
        s.license_dialog = Some(LicenseDialog { key: TextEdit::new(""), result: None, from_link: false });
    }),
    ("license-invalid", |s| {
        fixture(s);
        s.license_dialog = Some(LicenseDialog { key: TextEdit::new("WAX1-not-a-real-key"), result: None, from_link: false });
        crate::actions::verify_license_input(s);
    }),
    ("licensed", |s| {
        fixture(s);
        s.license = Some(waxseal_core::license::License {
            key: "WAX1-…".into(),
            id: "lic_DEMO".into(),
            email: "jane@example.com".into(),
            name: "Jane Doe".into(),
            major: 1,
            edition: "standard".into(),
            issued_at: fixed_now().timestamp(),
        });
        s.refresh_entitlement();
        s.screen = Screen::Settings;
    }),
    ("settings", |s| {
        fixture(s);
        s.screen = Screen::Settings;
    }),
    ("templates", |s| {
        fixture(s);
        s.screen = Screen::Templates;
        let t = templates::builtin().into_iter().find(|t| t.id == "soap").expect("soap");
        s.template_edit = Some(TemplateEditor::new(&t));
    }),
    ("templates-custom", |s| {
        fixture(s);
        s.screen = Screen::Templates;
        let t = waxseal_core::model::Template {
            id: "t_DEMOCUSTOM".into(),
            name: "Deposition prep".into(),
            audience: "Your own".into(),
            description: "Witness preparation sessions.".into(),
            builtin: false,
            style: "Neutral and factual. Quote the witness where the exact words matter, with timestamps.".into(),
            header_note: "Privileged & confidential — attorney work product".into(),
            sections: vec![
                waxseal_core::model::TemplateSection {
                    id: "topics".into(),
                    title: "Topics covered".into(),
                    instruction: "Each topic discussed with the witness, in order.".into(),
                },
                waxseal_core::model::TemplateSection {
                    id: "testimony".into(),
                    title: "Key testimony".into(),
                    instruction: "What the witness said that matters, quoted where possible.".into(),
                },
                waxseal_core::model::TemplateSection {
                    id: "weak_points".into(),
                    title: "Weak points".into(),
                    instruction: "Answers that were unclear, inconsistent or likely to be challenged.".into(),
                },
            ],
            action_items: true,
            decisions: false,
            follow_ups: true,
        };
        s.library.templates.push(t.clone());
        s.template_edit = Some(TemplateEditor::new(&t));
    }),
    ("consulting", |s| {
        fixture(s);
        s.selected = Some("m_DEMO000000000003".into());
    }),
    ("consent-guide", |s| {
        fixture(s);
        s.screen = Screen::ConsentGuide;
    }),
    ("confirm-delete", |s| {
        fixture(s);
        s.confirm = Some(Confirm::DeleteMeeting("m_DEMO000000000001".into()));
    }),
    ("toast", |s| {
        fixture(s);
        s.toast = Some(Toast { text: "Exported 2026-12-02 Rivera v Northwind intake call.pdf".into(), error: false, until: 1e9 });
    }),
    ("error-toast", |s| {
        fixture(s);
        s.toast = Some(Toast { text: "Couldn't start audio capture: no microphone was found".into(), error: true, until: 1e9 });
    }),
    ("onboarding-welcome", |s| onboarding(OnboardingStep::Welcome)(s)),
    ("onboarding-privacy", |s| onboarding(OnboardingStep::Privacy)(s)),
    ("onboarding-passcode", |s| {
        onboarding(OnboardingStep::Privacy)(s);
        s.onboarding_passcode = true;
        s.passcode_form = Some(PasscodeForm::new());
    }),
    ("onboarding-permissions", |s| {
        onboarding(OnboardingStep::Permissions)(s);
        s.mic_permission = Some(true);
        s.system_test = Some(Ok(-24.0));
    }),
    ("onboarding-permissions-denied", |s| {
        onboarding(OnboardingStep::Permissions)(s);
        s.mic_permission = Some(false);
        s.system_test = Some(Err("System audio is silent — permission may be missing, or the output is muted.".into()));
    }),
    ("onboarding-models", |s| {
        onboarding(OnboardingStep::Models)(s);
        s.stt_model = ModelState::Ready;
        s.llm_model = ModelState::Downloading { done: 1_120_000_000, total: 2_497_281_120 };
    }),
    ("onboarding-consent", |s| onboarding(OnboardingStep::Consent)(s)),
    ("onboarding-finish", |s| onboarding(OnboardingStep::Finish)(s)),
    ("locked", |s| {
        fixture(s);
        s.phase = Phase::Locked;
        s.protection = Some(Protection::Passcode { kdf: waxseal_core::crypto::KdfParams::DEFAULT, salt: String::new(), wrapped_key: String::new() });
    }),
    ("locked-error", |s| {
        fixture(s);
        s.phase = Phase::Locked;
        s.unlock_error = Some("That passcode isn't right".into());
    }),
    ("loading", |s| s.phase = Phase::Loading),
    ("failed", |s| s.phase = Phase::Failed("The key for your library is missing from the system keychain.".into())),
];

#[allow(dead_code)]
pub fn is_trial_expired(s: &App) -> bool {
    matches!(s.entitlement, Entitlement::TrialExpired { .. })
}
