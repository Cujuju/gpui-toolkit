use super::*;
use cujuju_core::process::display_command;
use std::cell::{Cell, RefCell};

const IMAGE: &str = "docs/images/dashboard-dark.png";
const BRANCH: &str = "release/screenshots-v1.2.3";
const URL: &str = "https://github.com/example/app/pull/1";
const BUILD: &str = "cargo build";

/// Answers by command prefix. The latest matching answer wins.
struct Fake {
    answers: Vec<(String, std::result::Result<&'static str, &'static str>)>,
    ran: RefCell<Vec<String>>,
    captures: Cell<usize>,
}

impl Fake {
    fn new() -> Self {
        let answers = [
            ("git branch", "main"),
            ("git status", "changed"),
            ("gh pr create", URL),
        ];
        Self {
            answers: answers.map(|(k, v)| (k.into(), Ok(v))).into(),
            ran: RefCell::default(),
            captures: Cell::default(),
        }
    }
    fn answer(mut self, command: &str, with: &'static str) -> Self {
        self.answers.push((command.into(), Ok(with)));
        self
    }
    fn fail(mut self, command: &str) -> Self {
        self.answers.push((command.into(), Err("failed")));
        self
    }
    fn run(&self, args: &[&str]) -> Result<()> {
        let args: Vec<String> = args.iter().map(|&arg| arg.into()).collect();
        let options = PromoteOptions {
            repo: "example/app",
            build: ("cargo", &["build"]),
            commands: self,
        };
        promote_screenshots(&options, &args, || {
            self.captures.set(self.captures.get() + 1);
            assert_eq!(self.ran.borrow().last().unwrap(), BUILD);
            Ok(vec![IMAGE.into()])
        })
    }
    fn promote(&self) -> Result<()> {
        self.run(&["promote", "v1.2.3"])
    }
}

impl CommandRunner for Fake {
    fn run(&self, program: &str, args: &[&str]) -> std::result::Result<String, CommandError> {
        let command = display_command(program, args);
        self.ran.borrow_mut().push(command.clone());
        let answer = self
            .answers
            .iter()
            .rfind(|(prefix, _)| command.starts_with(prefix));
        match answer.map_or(Ok(""), |(_, answer)| *answer) {
            Ok(output) => Ok(output.into()),
            Err(message) => Err(CommandError {
                command,
                message: message.into(),
            }),
        }
    }
}

#[test]
fn only_a_real_promotion_runs_and_bad_arguments_are_refused() {
    let fake = Fake::new();
    fake.run(&["nightly"]).unwrap();
    fake.run(&[]).unwrap();
    fake.run(&["promote", "1.2.3", "--dry-run"]).unwrap();
    fake.run(&["promote", "--dry-run", "1.2.3"]).unwrap();
    for args in [
        &["promote"][..],
        &["promote", "--dry-run"],
        &["promote", "1.2.3", "--dryrun"],
        &["promote", "1.2.3", "1.2.4"],
        &["promote", "v"],
        &["promote", "1..2"],
        &["promote", "1.2.3-beta"],
        &["promote", "v", "--dry-run"],
    ] {
        let error = fake.run(args).unwrap_err().to_string();
        assert!(error.contains("usage"), "{error}");
    }
    assert!(fake.ran.borrow().is_empty());
    assert_eq!(fake.captures.get(), 0);
}

#[test]
fn another_branch_or_commit_is_refused_before_the_build() {
    for (command, answer) in [
        ("git branch", "feature"),
        ("git rev-parse origin/main", "different"),
    ] {
        let fake = Fake::new().answer(command, answer);
        let error = fake.promote().unwrap_err().to_string();
        assert!(error.contains("main at origin/main"), "{error}");
        assert_eq!(fake.ran.borrow()[0], "git fetch origin main");
        assert!(!fake.ran.borrow().iter().any(|c| c == BUILD));
        assert_eq!(fake.captures.get(), 0);
    }
}

#[test]
fn a_failed_build_stops_and_unchanged_images_end_quietly() {
    let fake = Fake::new().fail(BUILD);
    assert!(fake.promote().is_err());
    assert_eq!(fake.captures.get(), 0);
    let fake = Fake::new().answer("git status", "");
    fake.promote().unwrap();
    assert_eq!(fake.captures.get(), 1);
    let last = format!("git status --porcelain -- {IMAGE}");
    assert_eq!(*fake.ran.borrow().last().unwrap(), last);
}

#[test]
fn only_captured_paths_are_pushed_and_main_is_restored() {
    let fake = Fake::new();
    fake.promote().unwrap();
    let ran = fake.ran.borrow();
    let title = "\"docs: refresh screenshots for v1.2.3\"";
    assert_eq!(
        ran[6..11],
        [
            format!("git switch -C {BRANCH}"),
            format!("git add -- {IMAGE}"),
            format!("git commit -m {title} -- {IMAGE}"),
            format!("git push --force -u origin {BRANCH}"),
            "git switch main".into(),
        ]
    );
    for (command, at) in [("list", 11), ("create", 12)] {
        let start = format!("gh pr {command} --repo example/app --base main --head {BRANCH}");
        assert!(ran[at].starts_with(&start), "{}", ran[at]);
    }
    assert_eq!(ran[13..], [format!("gh pr merge {URL} --auto --squash")]);
}

#[test]
fn a_failed_push_restores_main_and_is_reported() {
    let fake = Fake::new().fail("git push");
    let error = fake.promote().unwrap_err().to_string();
    assert!(error.contains("git push"), "{error}");
    assert_eq!(*fake.ran.borrow().last().unwrap(), "git switch main");
}

#[test]
fn an_open_pull_request_is_reused_and_merge_failures_only_warn() {
    let merge = format!("gh pr merge {URL}");
    for fake in [
        Fake::new().fail(&format!("{merge} --auto")),
        Fake::new().fail(&merge),
    ] {
        let fake = fake.answer("gh pr list", URL);
        fake.promote().unwrap();
        let ran = fake.ran.borrow();
        assert!(!ran.iter().any(|c| c.starts_with("gh pr create")));
        assert_eq!(
            ran[ran.len() - 2..],
            [
                format!("{merge} --auto --squash"),
                format!("{merge} --squash")
            ]
        );
    }
}
