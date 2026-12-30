use crate::fixtures::ssh::generate_key;
use shardpacer::protocol::{Reply, Request};
use shardpacer::runner::Registration;
use shardpacer::{batch, domain::*, service};
use std::fs;
use std::io::Read;
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub(crate) fn pytest_python() -> String {
    std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into())
}

pub fn binary() -> &'static str {
    // A standalone cdylib has no Rust test harness. Build it once for a cold
    // cargo test, or exercise the already packaged pair from the release.
    static PROGRAM: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        if let Ok(path) = std::env::var("SHARDPACER_TEST_BINARY") {
            assert!(Path::new(&path).is_absolute());
            return path;
        }
        let program = env!("CARGO_BIN_EXE_shardpacer");
        let mut build = Command::new(env!("CARGO"));
        build.current_dir(env!("CARGO_MANIFEST_DIR")).args([
            "build",
            "--locked",
            "-p",
            "shardpacer-pytest-hook",
        ]);
        if Path::new(program).parent().unwrap().ends_with("release") {
            build.arg("--release");
        }
        assert!(build.status().unwrap().success());
        program.into()
    });
    &PROGRAM
}

struct Background(Child);
impl Drop for Background {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub struct Fixture {
    _disk: tempfile::TempDir,
    _runtime: tempfile::TempDir,
    _agent: Background,
    _sshd: Background,
    pub root: PathBuf,
    pub socket: PathBuf,
    pub registration: Registration,
}
impl Fixture {
    pub(crate) fn agent_socket(&self) -> PathBuf {
        self._runtime.path().join("agent")
    }

    pub fn new(slots: u32) -> Self {
        Self::with_binary(slots, binary())
    }
    pub(crate) fn with_binary(slots: u32, program: &str) -> Self {
        Self::ssh_fixture(slots, program, 10, None)
    }
    pub(crate) fn ssh_fixture(
        slots: u32,
        program: &str,
        session_limit: u32,
        hook: Option<&str>,
    ) -> Self {
        let state = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(std::env::var_os("HOME").unwrap()).join(".local/state")
            });
        fs::create_dir_all(&state).unwrap();
        let disk = tempfile::Builder::new()
            .prefix("shardpacer-test-")
            .tempdir_in(state)
            .unwrap();
        let root = disk.path().to_path_buf();
        let runtime = tempfile::Builder::new()
            .prefix("sp-")
            .tempdir_in("/tmp")
            .unwrap();
        let agent_socket = runtime.path().join("agent");
        let agent = Background(
            Command::new("ssh-agent")
                .args(["-D", "-a"])
                .arg(&agent_socket)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        );
        let client = root.join("client");
        generate_key(&client);
        let limit = Instant::now() + Duration::from_secs(5);
        while !agent_socket.exists() {
            assert!(Instant::now() < limit);
            std::thread::sleep(Duration::from_millis(5));
        }
        let add = Command::new("ssh-add")
            .env("SSH_AUTH_SOCK", &agent_socket)
            .arg(&client)
            .output()
            .unwrap();
        assert!(
            add.status.success(),
            "{}",
            String::from_utf8_lossy(&add.stderr)
        );
        let hostkey = root.join("hostkey");
        generate_key(&hostkey);
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let conf = root.join("sshd.conf");
        fs::write(&conf,format!("Port {port}\nListenAddress 127.0.0.1\nHostKey {}\nPidFile {}\nAuthorizedKeysFile {}\nPasswordAuthentication no\nKbdInteractiveAuthentication no\nUsePAM no\nAllowTcpForwarding no\nX11Forwarding no\n",hostkey.display(),root.join("sshd.pid").display(),client.with_extension("pub").display())).unwrap();
        {
            use std::io::Write;
            use std::os::unix::fs::PermissionsExt;
            let mut config = std::fs::OpenOptions::new()
                .append(true)
                .open(&conf)
                .unwrap();
            writeln!(config, "MaxSessions {session_limit}").unwrap();
            if let Some(script) = hook {
                let path = root.join("ssh-test.sh");
                fs::write(&path, script).unwrap();
                fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
                writeln!(config, "ForceCommand {}", path.display()).unwrap();
            }
        }
        let mut sshd = Background(
            Command::new("/usr/sbin/sshd")
                .args(["-D", "-e", "-f"])
                .arg(&conf)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(fs::File::create(root.join("sshd.log")).unwrap())
                .spawn()
                .unwrap(),
        );
        let limit = Instant::now() + Duration::from_secs(5);
        while TcpStream::connect(("127.0.0.1", port)).is_err() {
            assert!(
                sshd.0.try_wait().unwrap().is_none() && Instant::now() < limit,
                "{}",
                fs::read_to_string(root.join("sshd.log")).unwrap()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        let pins = root.join("known_hosts");
        fs::write(
            &pins,
            format!(
                "[127.0.0.1]:{port} {}",
                fs::read_to_string(hostkey.with_extension("pub")).unwrap()
            ),
        )
        .unwrap();
        let user =
            String::from_utf8(Command::new("id").arg("-un").output().unwrap().stdout).unwrap();
        let registration = Registration {
            host: "fixture".to_string().try_into().unwrap(),
            ssh: format!("ssh://{}@127.0.0.1:{port}", user.trim()),
            slots,
            min_free_bytes: 10_000_000_000,
            known_hosts: pins,
            binary: program.into(),
            state: Some(root.join("runner")),
        };
        let socket = runtime.path().join("controller.sock");
        let start = Command::new(program)
            .args(["--server"])
            .arg(&socket)
            .args(["server", "start"])
            .env("SHARDPACER_STATE_DIR", root.join("controller"))
            .env("SSH_AUTH_SOCK", &agent_socket)
            .output()
            .unwrap();
        assert!(
            start.status.success(),
            "{}",
            String::from_utf8_lossy(&start.stderr)
        );
        Self {
            _disk: disk,
            _runtime: runtime,
            _agent: agent,
            _sshd: sshd,
            root,
            socket,
            registration,
        }
    }
    pub fn stop_controller(&self) {
        assert!(matches!(self.call(&Request::Stop), Reply::Stopped));
    }
    pub fn start_controller(&self) {
        let start = Command::new(&self.registration.binary)
            .arg("--server")
            .arg(&self.socket)
            .args(["server", "start"])
            .env("SHARDPACER_STATE_DIR", self.root.join("controller"))
            .env("SSH_AUTH_SOCK", self.agent_socket())
            .output()
            .unwrap();
        assert!(
            start.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&start.stderr),
            fs::read_to_string(self.root.join("controller/service.log")).unwrap_or_default()
        );
    }
    /// Reconfigure only this fixture's disposable SSH endpoint while the controller is stopped.
    pub fn replace_host_key(&mut self, original: bool) {
        self._sshd.0.kill().unwrap();
        self._sshd.0.wait().unwrap();
        let hostkey = self.root.join("hostkey");
        if original {
            fs::rename(self.root.join("original-key"), &hostkey).unwrap();
            fs::rename(
                self.root.join("original-key.pub"),
                hostkey.with_extension("pub"),
            )
            .unwrap();
        } else {
            fs::rename(&hostkey, self.root.join("original-key")).unwrap();
            fs::rename(
                hostkey.with_extension("pub"),
                self.root.join("original-key.pub"),
            )
            .unwrap();
            generate_key(&hostkey);
        }
        self.launch_sshd();
    }

    pub(crate) fn increase_session_limit(&mut self) {
        self._sshd.0.kill().unwrap();
        self._sshd.0.wait().unwrap();
        let conf = self.root.join("sshd.conf");
        let text = fs::read_to_string(&conf).unwrap();
        assert!(text.contains("MaxSessions 1\n"));
        fs::write(&conf, text.replace("MaxSessions 1\n", "MaxSessions 10\n")).unwrap();
        self.launch_sshd();
    }

    fn launch_sshd(&mut self) {
        let conf = self.root.join("sshd.conf");
        let log = fs::OpenOptions::new()
            .append(true)
            .open(self.root.join("sshd.log"))
            .unwrap();
        self._sshd = Background(
            Command::new("/usr/sbin/sshd")
                .args(["-D", "-e", "-f"])
                .arg(conf)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(log)
                .spawn()
                .unwrap(),
        );
        let port: u16 = self
            .registration
            .ssh
            .rsplit(':')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while TcpStream::connect(("127.0.0.1", port)).is_err() {
            assert!(self._sshd.0.try_wait().unwrap().is_none() && Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    pub fn start_attempt(&self, grant: &Start, job: &shardpacer::runner::Job) {
        let reply = self.call(&Request::RunnerStart {
            grant: Box::new(grant.clone()),
            job: job.clone(),
        });
        assert!(
            matches!(
                reply,
                Reply::RunnerAttempt {
                    response: shardpacer::runner::AgentReply::Attempt { .. }
                }
            ),
            "{reply:?}"
        );
    }
    pub fn prioritize(&self, grant: &mut Start, priority: i64) {
        let Reply::PrioritySet { focus, .. } = self.call(&Request::BatchSetPriority {
            batch_id: grant.key.batch_id.clone(),
            priority,
        }) else {
            panic!("priority change")
        };
        grant.generation = Some(focus.generation);
    }
    pub fn call(&self, req: &Request) -> Reply {
        service::request(&self.socket, req).unwrap()
    }
    pub fn add(&self) {
        let response = self.call(&Request::RunnerAdd(self.registration.clone()));
        assert!(
            matches!(&response,Reply::Runner(s) if s.status=="ready" && s.free_slots==self.registration.slots),
            "registration {response:?}; SSH: {}; service: {}",
            fs::read_to_string(self.root.join("sshd.log")).unwrap(),
            fs::read_to_string(self.root.join("controller/service.log")).unwrap()
        );
    }
    pub fn grant(&self, text: &str, attempt: &str, slot: &str) -> (Start, shardpacer::runner::Job) {
        let path = self.root.join(format!("checkout-{attempt}"));
        fs::create_dir(&path).unwrap();
        fs::write(path.join("test_example.py"), text).unwrap();
        let selector = "test_example.py::test_case".to_string();
        let identity = TestIdentity {
            source: "repo".into(),
            adapter: "pytest/v1".into(),
            logical_path: selector.clone(),
            parameters: Default::default(),
            manifest: [("test_example.py".into(), digest(text.as_bytes()))].into(),
        };
        let snapshot: SnapshotId = digest(text.as_bytes()).try_into().unwrap();
        let batch = service::submit_collected(
            &self.socket,
            batch::Submission {
                git_revision: false,
                git_commit_object: false,
                adapter: Default::default(),
                source: "repo".into(),
                snapshot: "work".into(),
                environment: "linux".into(),
                priority: 0,
                request_id: None,
                groups: vec![],
                single_session: false,
                pytest_retry: Default::default(),
                pytest_parallel: Default::default(),
            },
            std::slice::from_ref(&selector),
            std::slice::from_ref(&selector),
            snapshot.clone(),
        )
        .unwrap();
        let Reply::Focus(focus) = self.call(&Request::QueueFocus) else {
            panic!("missing focus")
        };
        let grant = Start {
            key: AttemptKey {
                batch_id: batch,
                test_id: identity.id().unwrap(),
                attempt_id: attempt.to_string().try_into().unwrap(),
            },
            snapshot_id: snapshot,
            identity,
            environment: "linux".into(),
            host_id: self.registration.host.clone(),
            worker_id: slot.to_string().try_into().unwrap(),
            block_id: format!("block-{attempt}").try_into().unwrap(),
            occupancy_id: format!("occ-{attempt}").try_into().unwrap(),
            purpose: Purpose::Regular,
            generation: Some(focus.generation),
            selector: Some(selector),
            required: vec!["stdout".into()],
        };
        (
            grant,
            shardpacer::runner::Job {
                gradle_selection: None,
                git_revision: None,
                adapter: Default::default(),
                checkout: path,
                python: PathBuf::from(pytest_python()),
            },
        )
    }
    pub fn until_released(&self, grant: &Start) {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let r = self.call(&Request::RunnerReconcile {
                attempt_id: grant.key.attempt_id.clone(),
            });
            match r {
                Reply::RunnerAttempt {
                    response: shardpacer::runner::AgentReply::Released { occupancy },
                } => {
                    assert_eq!(occupancy, grant.occupancy_id);
                    break;
                }
                Reply::RunnerAttempt {
                    response: shardpacer::runner::AgentReply::Attempt { .. },
                } => (),
                other => panic!("reconcile {other:?}"),
            }
            assert!(Instant::now() < deadline, "runner did not finish");
            std::thread::sleep(Duration::from_millis(15));
        }
    }
    pub fn verify_pass(&self, grant: &Start) {
        let Reply::Attempt { record } = self.call(&Request::AttemptShow {
            attempt_id: grant.key.attempt_id.clone(),
        }) else {
            panic!("attempt missing")
        };
        let finish = record.result.unwrap();
        if finish.outcome != Outcome::Passed {
            let mut details = String::new();
            for obj in finish.artifacts.values() {
                fs::File::open(self.root.join("controller/objects").join(&obj.sha256))
                    .unwrap()
                    .read_to_string(&mut details)
                    .unwrap();
            }
            panic!("result {finish:?}, diagnostics {details}");
        }
        assert!(record.ack.is_some());
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = service::request(&self.socket, &Request::Stop);
    }
}
