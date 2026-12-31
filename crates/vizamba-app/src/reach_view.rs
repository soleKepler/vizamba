use iced::widget::row;
use iced::{Alignment, Element, Length};
use vizamba_core::reach::{self, Advice, Finding};
use vizamba_core::subsonic::Client;

use super::*;

#[derive(Default)]
pub(super) struct Reach {
    testing: bool,
    /// What the last test found, and the address it was for: a changed address does not show it.
    report: Option<(String, Finding)>,
}

#[derive(Debug, Clone)]
pub(super) enum Msg {
    Test,
    Done(String, Finding),
}

fn advice_words(a: Advice) -> Option<&'static str> {
    match a {
        Advice::AwayFromHome => Some(i18n::tr("This address only works at home. To listen away from home, use a VPN such as Tailscale, or reach your server over HTTPS.")),
        Advice::AwayFromHomeAndPlain => Some(i18n::tr("This address only works at home, and it is not encrypted. To listen away from home, use a VPN such as Tailscale, or reach your server over HTTPS.")),
        Advice::None | Advice::Unencrypted => None,
    }
}

/// What a test found, in words. `advice` is for the address that was tried: a server that cannot be reached at an address that
/// only works at home is told so.
fn finding_words(f: &Finding, advice: Advice) -> String {
    let at_home_only = matches!(advice, Advice::AwayFromHome | Advice::AwayFromHomeAndPlain);
    match f {
        Finding::Reached { server, version, millis } => i18n::trf("Reached {} in {} ms, and the login works.", &[format!("{server} {version}").trim().to_string(), millis.to_string()]),
        Finding::WrongLogin => i18n::tr("Reached the server, but it does not accept this user name and password.").to_string(),
        Finding::ServerSays(words) => i18n::trf("The server answered, but said: {}", &[words.clone()]),
        Finding::NotAMusicServer => i18n::tr("Something answered, but it is not a music server. Check the address: it may need a path such as /navidrome.").to_string(),
        Finding::HttpStatus(code) => i18n::trf("The web server answered with the error {}. Check the address: it may need a path such as /navidrome.", &[code.to_string()]),
        Finding::Unreachable if at_home_only => i18n::tr("Nothing answered at this address. It only works on your home network: are you on it? Away from home you need a VPN such as Tailscale.").to_string(),
        Finding::Unreachable => i18n::tr("Nothing answered at this address. Check the address, and that the server is running.").to_string(),
        Finding::TimedOut if at_home_only => i18n::tr("The server did not answer in time. This address only works on your home network: are you on it? Away from home you need a VPN such as Tailscale.").to_string(),
        Finding::TimedOut => i18n::tr("The server did not answer in time. Check the address, and that the server is running.").to_string(),
        Finding::Certificate => i18n::tr("The server answered, but its certificate is not trusted (it may be expired, self-signed or for another name).").to_string(),
        Finding::BadAddress(words) => i18n::trf("This address cannot be used: {}", &[words.clone()]),
        Finding::Other(words) => i18n::trf("Could not reach the server: {}", &[words.clone()]),
    }
}

/// Why reading from the server failed without a button (at the program's start, in a sync). TEST's words where they hold for a
/// server that has answered before: its advice about the address's path would not. A reply that cannot be read is said so;
/// what is not the server's doing (this computer's own storage) keeps its reason.
pub(super) fn failure_words(error: vizamba_core::subsonic::Error, address: &str) -> String {
    use vizamba_core::subsonic::Error;
    let unreadable = matches!(error, Error::BadResponse(_) | Error::Http(_));
    let raw = error.to_string();
    match reach::find(&Err(error), 0) {
        Finding::HttpStatus(code) => i18n::trf("The web server answered with the error {}.", &[code.to_string()]),
        found @ (Finding::WrongLogin | Finding::ServerSays(_) | Finding::Unreachable | Finding::TimedOut | Finding::Certificate) => finding_words(&found, reach::advice_for(address)),
        _ if unreadable => i18n::tr("The server's answer could not be read.").into(),
        _ => raw,
    }
}

impl App {
    /// The muted line under the login's fields, for an address that only works at home.
    pub(super) fn reach_line(&self) -> Option<Element<'_, Message>> {
        advice_words(reach::advice_for(&self.form.url)).map(|w| text(w).size(ty::CAPTION).color(pal().text_secondary).width(Length::Fill).into())
    }

    /// The TEST button: with the other words buttons of the login.
    pub(super) fn reach_button(&self) -> Element<'_, Message> {
        let ready = !self.form.url.trim().is_empty() && !self.reach.testing;
        text_button(if self.reach.testing { i18n::tr("TESTING…") } else { i18n::tr("TEST") }.to_string(), self.accent, false).on_press_maybe(ready.then_some(Message::Reach(Msg::Test))).into()
    }

    /// Is there a finding for the address in the field (so `reach_result` has something to show)?
    pub(super) fn reach_has_result(&self) -> bool {
        self.reach.report.as_ref().is_some_and(|(address, _)| address == self.form.url.trim())
    }

    /// What the last test found, under the buttons (nothing for another address than the one in the field).
    pub(super) fn reach_result(&self) -> Element<'_, Message> {
        let Some((address, found)) = self.reach.report.as_ref().filter(|(a, _)| a == self.form.url.trim()) else {
            return Space::new().height(Length::Fixed(0.0)).into();
        };
        let good = matches!(found, Finding::Reached { .. });
        let glyph = if good { icon(ph::CHECK_CIRCLE, icon_size::S).color(self.accent) } else { icon(ph::WARNING, icon_size::S).color(pal().text_secondary) };
        let words = finding_words(found, reach::advice_for(address));
        row![glyph, text(words).size(ty::CAPTION).color(pal().text_secondary).width(Length::Fill)].spacing(space::XS).align_y(Alignment::Start).into()
    }

    /// A new CONNECT: what was found before is old.
    pub(super) fn reach_forget(&mut self) {
        self.reach.report = None;
    }

    /// A failed CONNECT says what TEST would say, in TEST's place: one line under the buttons, not two.
    pub(super) fn reach_failed(&mut self, address: &str, found: Finding) {
        self.server_status.clear();
        self.reach.report = Some((address.to_string(), found));
    }

    pub(super) fn reach_update(&mut self, m: Msg) {
        match m {
            Msg::Test => {
                let address = self.form.url.trim().to_string();
                let (user, chosen) = (self.form.user.trim().to_string(), self.form.kind.chosen());
                // As RECONNECT: the field is emptied after a login, and the saved password stands for it.
                let pass = msg_library::password_for(self.form.pass.clone(), (&self.form.url, &user), (&self.server_url, &self.server_user), credentials::load);
                match Client::new(&address, &user, &pass) {
                    Err(e) => self.reach.report = Some((address, Finding::BadAddress(e.to_string()))),
                    Ok(_) => {
                        self.reach.testing = true;
                        self.spawn(async move {
                            let kind = match chosen {
                                Some(k) => k,
                                None => Client::detect_kind(&address).await,
                            };
                            let found = match Client::with_kind(kind, &address, &user, &pass) {
                                Ok(client) => reach::test(&client).await,
                                Err(e) => Finding::BadAddress(e.to_string()),
                            };
                            Message::Reach(Msg::Done(address, found))
                        });
                    }
                }
            }
            Msg::Done(address, found) => {
                self.reach.testing = false;
                self.reach.report = Some((address, found));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_read_is_said_without_the_librarys_words() {
        use vizamba_core::subsonic::Error;
        let said = |e| failure_words(e, "https://music.example.com");
        assert_eq!(said(Error::BadResponse("expected value at line 1".into())), "The server's answer could not be read.");
        assert_eq!(said(Error::Api { code: 40, message: "no".into() }), "Reached the server, but it does not accept this user name and password.");
        assert_eq!(said(Error::Storage("disk full".into())), "could not keep the library: disk full");
    }

    #[test]
    fn every_finding_has_words_and_a_home_only_address_is_told_so() {
        let all = [
            Finding::Reached { server: "navidrome".into(), version: "0.60.0".into(), millis: 42 },
            Finding::WrongLogin,
            Finding::ServerSays("x".into()),
            Finding::NotAMusicServer,
            Finding::HttpStatus(404),
            Finding::Unreachable,
            Finding::TimedOut,
            Finding::Certificate,
            Finding::BadAddress("x".into()),
            Finding::Other("x".into()),
        ];
        for f in &all {
            assert!(!finding_words(f, Advice::None).is_empty(), "{f:?}");
        }
        assert!(finding_words(&Finding::Reached { server: "navidrome".into(), version: "0.60.0".into(), millis: 42 }, Advice::None).contains("navidrome 0.60.0 in 42 ms"));
        assert!(finding_words(&Finding::Unreachable, Advice::AwayFromHome).contains("home network"));
        assert!(!finding_words(&Finding::Unreachable, Advice::None).contains("home network"));
        assert!(advice_words(Advice::AwayFromHomeAndPlain).is_some_and(|w| w.contains("not encrypted")));
        assert!(advice_words(Advice::None).is_none() && advice_words(Advice::Unencrypted).is_none());
    }
}
