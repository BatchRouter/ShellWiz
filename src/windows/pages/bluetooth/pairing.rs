//! Pairing one device, with the questions Windows asks on the way.
use super::{apartment, failed};
use std::{
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        mpsc::{self, Receiver},
    },
    thread,
    time::Duration,
};
use windows::{
    Devices::Enumeration::{
        DeviceInformation, DeviceInformationCustomPairing, DevicePairingKinds,
        DevicePairingRequestedEventArgs, DevicePairingResultStatus,
    },
    Foundation::TypedEventHandler,
    core::{HSTRING, Ref, Result},
};

/// A question nobody answers is turned down after this long.
const ANSWER_TIME: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Prompt {
    /// Both sides should show this number.
    Confirm { question: u64, number: String },
    /// The device has a code of its own.
    Enter { question: u64, digits: bool },
    /// To be typed on the device. Nothing to answer here.
    Show { code: String },
}

#[derive(Default)]
struct Talk {
    prompt: Option<Prompt>,
    /// Numbers the questions, so a late answer never reaches the next one.
    question: u64,
    answer: Option<Option<String>>,
    cancelled: bool,
}

#[derive(Default)]
struct Dialogue {
    talk: Mutex<Talk>,
    answered: Condvar,
    wake: Mutex<Option<Box<dyn Fn() + Send>>>,
}

impl Dialogue {
    fn talk(&self) -> MutexGuard<'_, Talk> {
        self.talk.lock().unwrap_or_else(|held| held.into_inner())
    }

    fn wake(&self) {
        if let Some(wake) = &*self.wake.lock().unwrap_or_else(|held| held.into_inner()) {
            wake();
        }
    }

    fn show(&self, prompt: impl FnOnce(u64) -> Prompt) -> u64 {
        let mut talk = self.talk();
        talk.question += 1;
        talk.answer = None;
        let question = talk.question;
        talk.prompt = Some(prompt(question));
        drop(talk);
        self.wake();
        question
    }

    /// Waits for the person. `None` turns the question down.
    fn wait(&self) -> Option<String> {
        let talk = self.talk();
        let (mut talk, _) = self
            .answered
            .wait_timeout_while(talk, ANSWER_TIME, |talk| {
                talk.answer.is_none() && !talk.cancelled
            })
            .unwrap_or_else(|held| held.into_inner());
        talk.prompt = None;
        talk.answer.take().flatten()
    }

    fn answer(&self, question: u64, answer: Option<String>) {
        let mut talk = self.talk();
        if talk.question == question {
            talk.answer = Some(answer);
            self.answered.notify_all();
        }
    }

    fn ask(&self, request: &DevicePairingRequestedEventArgs) -> Result<()> {
        let kind = request.PairingKind()?;
        if kind == DevicePairingKinds::ConfirmOnly {
            return request.Accept();
        }
        if kind == DevicePairingKinds::DisplayPin {
            let code = request.Pin()?.to_string();
            self.show(|_| Prompt::Show { code });
            return request.Accept();
        }
        // The answer comes from the window, long after this call.
        let wait = request.GetDeferral()?;
        if kind == DevicePairingKinds::ProvidePin {
            self.show(|question| Prompt::Enter {
                question,
                digits: false,
            });
            if let Some(code) = self.wait() {
                request.AcceptWithPin(&HSTRING::from(code))?;
            }
        } else if kind == DevicePairingKinds::ConfirmPinMatch {
            let number = request.Pin()?.to_string();
            self.show(|question| Prompt::Confirm { question, number });
            if self.wait().is_some() {
                request.Accept()?;
            }
        }
        wait.Complete()
    }
}

fn sentence(status: DevicePairingResultStatus) -> Option<&'static str> {
    use DevicePairingResultStatus as Status;
    Some(match status {
        Status::Paired | Status::AlreadyPaired => return None,
        Status::RejectedByHandler | Status::PairingCanceled => "Pairing was cancelled.",
        Status::AuthenticationFailure => "Pairing failed. Check the code and try again.",
        Status::AuthenticationTimeout => "Pairing took too long. Try again.",
        Status::ConnectionRejected | Status::NotReadyToPair => {
            "The device did not answer. Check that it is turned on and near the computer."
        }
        _ => "Bluetooth could not do that. Check the device and try again.",
    })
}

fn pair(device: &str, dialogue: &Arc<Dialogue>) -> Result<DevicePairingResultStatus> {
    let info = DeviceInformation::CreateFromIdAsync(&HSTRING::from(device))?.join()?;
    let custom = info.Pairing()?.Custom()?;
    let asking = dialogue.clone();
    let token = custom.PairingRequested(&TypedEventHandler::new(
        move |_: Ref<DeviceInformationCustomPairing>,
              request: Ref<DevicePairingRequestedEventArgs>| { asking.ask(request.ok()?) },
    ))?;
    let all = DevicePairingKinds::ConfirmOnly
        | DevicePairingKinds::DisplayPin
        | DevicePairingKinds::ProvidePin
        | DevicePairingKinds::ConfirmPinMatch;
    let result = custom.PairAsync(all).and_then(|ask| ask.join());
    custom.RemovePairingRequested(token)?;
    result?.Status()
}

/// A pairing under way. Dropping it turns down what is asked next.
pub struct Pairing {
    dialogue: Arc<Dialogue>,
    outcome: Receiver<std::result::Result<(), String>>,
}

impl Pairing {
    pub fn start(device: String, _known: Vec<String>, wake: impl Fn() + Send + 'static) -> Self {
        let dialogue = Arc::new(Dialogue::default());
        *dialogue
            .wake
            .lock()
            .unwrap_or_else(|held| held.into_inner()) = Some(Box::new(wake));
        let (sender, outcome) = mpsc::channel();
        let shared = dialogue.clone();
        thread::spawn(move || {
            let result = apartment(|| pair(&device, &shared));
            let result = match result.map(sentence) {
                Ok(None) => Ok(()),
                Ok(Some(text)) => Err(text.to_owned()),
                Err(error) => Err(failed(error)),
            };
            let _ = sender.send(result);
            shared.wake();
        });
        Self { dialogue, outcome }
    }

    pub fn prompt(&self) -> Option<Prompt> {
        self.dialogue.talk().prompt.clone()
    }

    pub fn answer(&self, question: u64, answer: Option<String>) {
        self.dialogue.answer(question, answer);
    }

    pub fn finished(&self) -> Option<std::result::Result<(), String>> {
        self.outcome.try_recv().ok()
    }
}

impl Drop for Pairing {
    fn drop(&mut self) {
        self.dialogue.talk().cancelled = true;
        self.dialogue.answered.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_reaches_only_the_question_it_was_for() {
        let dialogue = Dialogue::default();
        let first = dialogue.show(|question| Prompt::Enter {
            question,
            digits: false,
        });
        dialogue.answer(first + 1, Some("1".into()));
        assert!(dialogue.talk().answer.is_none());
        dialogue.answer(first, Some("0000".into()));
        assert_eq!(dialogue.wait().as_deref(), Some("0000"));
        assert!(dialogue.talk().prompt.is_none());
        assert_eq!(sentence(DevicePairingResultStatus::Paired), None);
    }
}
