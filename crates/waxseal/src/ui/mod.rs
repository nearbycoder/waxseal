//! The window's views.

pub mod dialogs;
pub mod library;
pub mod meeting;
pub mod onboarding;
pub mod settings;
pub mod templates;
pub mod widgets;

use rune::{Cx, El, ScrollSpec, col, text};
use rune_kit::shell::Page;
use rune_kit::{Markdown, ScrollBar};

use crate::state::*;
use crate::theme::{self, Ink};

pub const CONSENT_GUIDE: &str = include_str!("../../../../docs/legal/consent-guide.md");

fn consent_guide(cx: &mut Cx<App>, k: &rune_kit::Kit, ink: &Ink, back_to_onboarding: bool) -> El {
    let content =
        col()
            .key("consent-guide")
            .w_full()
            .h_full()
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .fill(ink.paper)
            .child(col().w_full().items_center().child(
                col().w_full().max_w(700.0).px(32.0).py(24.0).child(Markdown::new(CONSENT_GUIDE).selectable(true).style(theme::markdown(k, ink)).build(k)),
            ))
            .scroll_bar(k);
    let back =
        widgets::quiet_button("guide-back", if back_to_onboarding { "Back" } else { "Library" }, Some(&widgets::BACK), ink, |s, _| s.screen = Screen::Library);
    Page::new(content).title("Recording consent").leading(back).titlebar_inset(cx.titlebar_inset()).flat_main(true).build(k)
}

pub fn view(s: &App, cx: &mut Cx<App>) -> El {
    let dark = s.dark(cx.system_dark());
    let ink = Ink::get(dark);
    let k = theme::kit(&ink);
    let mut layer = Vec::new();
    let body = if s.screen == Screen::ConsentGuide {
        consent_guide(cx, &k, &ink, matches!(s.phase, Phase::Onboarding(_)))
    } else {
        match &s.phase {
            Phase::Loading => onboarding::loading(&ink),
            Phase::Onboarding(step) => onboarding::view(s, *step, &k, &ink),
            Phase::Locked => onboarding::unlock(s, &k, &ink),
            Phase::Failed(e) => onboarding::failed(e, &ink),
            Phase::Ready => match s.screen {
                Screen::Library | Screen::ConsentGuide => library::view(s, cx, &k, &ink, &mut layer),
                Screen::Templates => templates::view(s, cx, &k, &ink),
                Screen::Settings => settings::view(s, cx, &k, &ink),
            },
        }
    };
    dialogs::all(s, &k, &ink, &mut layer);
    rune_kit::root(col().key("root").w_full().h_full().fill(ink.paper).child(body), layer)
}

#[allow(dead_code)]
fn _unused() -> El {
    text("")
}
