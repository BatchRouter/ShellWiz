//! Pairing a new device and answering its questions.

use super::*;

/// What pairing needs from the person.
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
pub(super) struct Talk {
    pub(super) prompt: Option<Prompt>,
    /// Numbers the questions, so a late answer never reaches the next one.
    asked: u64,
    pub(super) answer: Option<(u64, Option<String>)>,
    waker: Option<Waker>,
    /// The person or the page gave up.
    over: bool,
    /// Set while the service is pairing, to cancel it.
    pairing: Option<(Connection, String)>,
}

/// The dialogue between the page and the agent.
#[derive(Clone)]
pub(super) struct Dialogue {
    pub(super) talk: Arc<Mutex<Talk>>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Dialogue {
    pub(super) fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            talk: Arc::default(),
            wake: Arc::new(wake),
        }
    }

    pub(super) fn talk(&self) -> MutexGuard<'_, Talk> {
        self.talk.lock().unwrap()
    }

    fn show(&self, code: String) {
        self.talk().prompt = Some(Prompt::Show { code });
        (self.wake)();
    }

    pub(super) fn ask(&self, prompt: impl FnOnce(u64) -> Prompt) -> u64 {
        let question = {
            let mut talk = self.talk();
            talk.asked += 1;
            talk.answer = None;
            talk.prompt = Some(prompt(talk.asked));
            talk.asked
        };
        (self.wake)();
        question
    }

    /// `None` turns the question down.
    pub(super) fn answer(&self, question: u64, answer: Option<String>) {
        let waker = {
            let mut talk = self.talk();
            if talk.asked != question || talk.answer.is_some() {
                return;
            }
            talk.answer = Some((question, answer));
            talk.prompt = None;
            talk.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
        (self.wake)();
    }

    pub(super) fn poll(&self, question: u64, waker: &Waker) -> Poll<Option<String>> {
        let mut talk = self.talk();
        if talk.over || talk.asked != question {
            return Poll::Ready(None);
        }
        match &talk.answer {
            Some((_, answer)) => Poll::Ready(answer.clone()),
            None => {
                talk.waker = Some(waker.clone());
                Poll::Pending
            }
        }
    }

    /// Waits for the person without holding up the connection.
    async fn wait(&self, question: u64) -> Option<String> {
        let timer = self.clone();
        thread::spawn(move || {
            thread::sleep(ANSWER_TIME);
            timer.answer(question, None);
        });
        poll_fn(|context| self.poll(question, context.waker())).await
    }

    /// The service gave up on its question.
    fn withdraw(&self) {
        let asked = self.talk().asked;
        self.answer(asked, None);
        self.talk().prompt = None;
        (self.wake)();
    }

    /// Turns everything down and stops the pairing.
    pub(super) fn abandon(&self) {
        let pairing = {
            let mut talk = self.talk();
            talk.over = true;
            talk.pairing.take()
        };
        self.withdraw();
        if let Some((bus, device)) = pairing {
            thread::spawn(move || call(&bus, &device, DEVICE, "CancelPairing", &()));
        }
    }
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.bluez.Error")]
pub(super) enum Refusal {
    #[zbus(error)]
    ZBus(zbus::Error),
    Rejected(String),
}

fn rejected() -> Refusal {
    Refusal::Rejected("Not allowed".into())
}

/// Answers the service's questions while one device is paired.
pub(super) struct Agent {
    pub(super) device: String,
    /// Devices that were already paired.
    pub(super) known: HashSet<String>,
    pub(super) dialogue: Dialogue,
}

impl Agent {
    fn check(&self, device: &ObjectPath<'_>) -> Result<(), Refusal> {
        if device.as_str() == self.device && !self.dialogue.talk().over {
            Ok(())
        } else {
            Err(rejected())
        }
    }

    async fn code(&self, device: &ObjectPath<'_>, digits: bool) -> Result<String, Refusal> {
        self.check(device)?;
        let question = self
            .dialogue
            .ask(|question| Prompt::Enter { question, digits });
        self.dialogue.wait(question).await.ok_or_else(rejected)
    }
}

#[zbus::interface(name = "org.bluez.Agent1")]
impl Agent {
    fn release(&self) {}

    async fn request_pin_code(&self, device: ObjectPath<'_>) -> Result<String, Refusal> {
        self.code(&device, false).await
    }

    fn display_pin_code(&self, device: ObjectPath<'_>, pincode: &str) -> Result<(), Refusal> {
        self.check(&device)?;
        self.dialogue.show(pincode.to_owned());
        Ok(())
    }

    async fn request_passkey(&self, device: ObjectPath<'_>) -> Result<u32, Refusal> {
        let code = self.code(&device, true).await?;
        passkey(&code).ok_or_else(rejected)
    }

    fn display_passkey(
        &self,
        device: ObjectPath<'_>,
        passkey: u32,
        _entered: u16,
    ) -> Result<(), Refusal> {
        self.check(&device)?;
        self.dialogue.show(format!("{passkey:06}"));
        Ok(())
    }

    async fn request_confirmation(
        &self,
        device: ObjectPath<'_>,
        passkey: u32,
    ) -> Result<(), Refusal> {
        self.check(&device)?;
        let number = format!("{passkey:06}");
        let question = self
            .dialogue
            .ask(|question| Prompt::Confirm { question, number });
        self.dialogue
            .wait(question)
            .await
            .map(drop)
            .ok_or_else(rejected)
    }

    /// The person already chose Pair for this device.
    pub(super) fn request_authorization(&self, device: ObjectPath<'_>) -> Result<(), Refusal> {
        self.check(&device)
    }

    pub(super) fn authorize_service(
        &self,
        device: ObjectPath<'_>,
        _uuid: &str,
    ) -> Result<(), Refusal> {
        if self.known.contains(device.as_str()) {
            return Ok(());
        }
        self.check(&device)
    }

    fn cancel(&self) {
        self.dialogue.withdraw();
    }
}

/// A passkey is at most six digits.
pub(super) fn passkey(code: &str) -> Option<u32> {
    let code = code.trim();
    (!code.is_empty() && code.len() <= 6 && code.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| code.parse().ok())
        .flatten()
}

/// One pairing in progress. Dropping it cancels.
pub struct Pairing {
    pub(super) dialogue: Dialogue,
    outcome: Outcome,
}

impl Pairing {
    /// `known` are the devices that are already paired.
    pub fn start(
        device: String,
        known: HashSet<String>,
        wake: impl Fn() + Clone + Send + Sync + 'static,
    ) -> Self {
        let dialogue = Dialogue::new(wake.clone());
        let agent = Agent {
            device,
            known,
            dialogue: dialogue.clone(),
        };
        let outcome = Outcome::of(wake, move || pair(agent));
        Self { dialogue, outcome }
    }

    pub fn prompt(&self) -> Option<Prompt> {
        self.dialogue.talk().prompt.clone()
    }

    pub fn answer(&self, question: u64, answer: Option<String>) {
        self.dialogue.answer(question, answer);
    }

    pub fn finished(&self) -> Option<Result<(), String>> {
        self.outcome.take()
    }
}

impl Drop for Pairing {
    fn drop(&mut self) {
        self.dialogue.abandon();
    }
}

fn pair(agent: Agent) -> Result<(), String> {
    let device = agent.device.clone();
    let dialogue = agent.dialogue.clone();
    // The service asks the agent of the connection that pairs.
    let register = || -> zbus::Result<Connection> {
        let bus = Builder::system()?
            .method_timeout(PAIR_TIME)
            .serve_at(AGENT_PATH, agent)?
            .build()?;
        let path = ObjectPath::try_from(AGENT_PATH)?;
        call(
            &bus,
            "/org/bluez",
            "org.bluez.AgentManager1",
            "RegisterAgent",
            &(path, "DisplayYesNo"),
        )?;
        Ok(bus)
    };
    let bus = register().map_err(|error| explain(&error))?;
    {
        let mut talk = dialogue.talk();
        if talk.over {
            return Ok(());
        }
        talk.pairing = Some((bus.clone(), device.clone()));
    }
    let paired = done(call(&bus, &device, DEVICE, "Pair", &()));
    let abandoned = {
        let mut talk = dialogue.talk();
        talk.pairing = None;
        talk.prompt = None;
        talk.over
    };
    paired.map_err(|error| explain(&error))?;
    if abandoned {
        return Ok(());
    }
    // A trusted device may reconnect by itself later.
    set(&bus, &device, DEVICE, "Trusted", true)
        .and_then(|()| done(call(&bus, &device, DEVICE, "Connect", &())))
        .map_err(|error| format!("Paired, but not connected. {}", explain(&error)))
}
