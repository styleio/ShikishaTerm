//! config/config.json: defines the desk / tab layout. See DESIGN.md chapter 7.4.
//! Looked up in the config folder beside the exe, then the config folder in the
//! current directory.
//!
//! Terminology: a "desk" is the unit you switch between (like a virtual
//! desktop). Its externalized contents form a "desk definition file".
//!
//! Settings are split into 3 kinds by role (everything the user owns lives
//! under the config folder):
//!   config/config.json  ... global settings + desk list (rarely changed)
//!   desks/*.json   ... desk definition files (copyable/shareable units)
//!   config/secrets.json ... credentials (can be encrypted, never share)

use anyhow::{Context as _, Result};
use serde::Deserialize;
use std::path::Path;

/// A repository somebody works on, named once.
///
/// It was never written down before: a project was worked out every time it
/// was wanted, by asking git what folder a folder belonged to. That inference
/// answered most questions and none of the hard ones -- where the checkout is
/// on *this* machine, which of two projects with the same folder name this is,
/// what this project needs before it can be built -- and each of those had to
/// be guessed separately, in a different place, with a different way of being
/// wrong. Writing it down once is what stops the guessing.
///
/// Everything here is absent-able. A settings file that has never heard of
/// projects keeps working exactly as it did, on the same inference; this is
/// what a folder can say instead of leaving it to be guessed.
#[derive(Debug, Clone, Deserialize, serde::Serialize, Default, PartialEq, Eq)]
pub struct ProjectSpec {
    /// What it is called. The name folders refer to it by, so two projects
    /// whose folders happen to share a name are still two projects
    pub name: String,
    /// Who it is, whatever it is called ([`project_uid_of`]): what anything
    /// kept about it outside this entry, or held while work for it runs, is
    /// kept under. Written by the app when the project is made, never shown
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uid: Option<String>,
    /// Where its own checkout is on this machine
    #[serde(default)]
    pub at: Option<String>,
    /// Where its own checkout is on the other machines it is worked on: one
    /// per machine, each the checkout that machine's worktrees are cut from.
    /// The same project on this PC and on a server is one project, with one
    /// set of rules, whichever of its checkouts a worktree is cut from
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub homes: Vec<ProjectHome>,
    /// What to run in a new worktree of it, for a project that cannot carry a
    /// devcontainer -- one that is built for Windows, or for a phone, or
    /// against hardware. Where there is a devcontainer, that is read instead
    /// and this is not asked for
    #[serde(default)]
    pub setup: Option<String>,
    /// The AI a MicroVM made for this project is given, by its command
    /// (`claude`), or `none`. Installed on the checkout's machine once, when
    /// it is made; every worktree copied from it has it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine_ai: Option<String>,
    /// What a MicroVM made for this project needs installed -- a language, a
    /// server, a tool -- one line each, run on the checkout's machine once,
    /// when it is made or when somebody says to. Every worktree copied from
    /// it has it. What each worktree needs of its own (`npm ci`) is `setup`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine_setup: Option<String>,
    /// Where the project is fetched from, the way a MicroVM fetches it:
    /// written when a checkout is made on one. A project that lives only on
    /// MicroVMs has no checkout here to read its remote off, so a checkout
    /// deleted there is made again from this
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    /// Written by one build only, for a whole project: that a machine of it
    /// was made private. What each checkout's machine is, is its own
    /// ([`ProjectHome::private`]); this is read once, to learn that from the
    /// service for the checkouts made then, and taken off
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub microvm_private: bool,
    /// The git account the column beside a folder of this project fetches,
    /// pulls and pushes with, and reads pull request numbers with: one of the
    /// app's `git_accounts` by name, or [`THIS_PC`]. Absent until somebody
    /// chooses, and absent it is the PC's own git, signing in as it already
    /// does -- which is what most people have, and never need to think about.
    /// The choice is for the day that fails: a PC holding two GitHub accounts,
    /// or a repository this PC's sign-in cannot see
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_account: Option<String>,
    /// What every branch of this project is called before its own name: teams
    /// that keep `yourname/` or `feat/` in front of a branch keep it here once,
    /// rather than typing it into every dialog and losing it on the one nobody
    /// typed it into. It stands in front of a name drawn as well as one typed,
    /// and in front of the one an AI writes later
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch_prefix: Option<String>,
    /// Where this project's worktrees go: one folder, begun with
    /// `{worktrees}` (the app's own place) or `{origin_folder}` (this
    /// checkout), or an absolute path -- `{origin_folder}\..` is beside the
    /// checkout. Absent is [`crate::worktree::default_placement`], shown as it
    /// is written. Only where; what each worktree's folder is called is
    /// worked out from its name (see [`crate::worktree::Placement`])
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placement: Option<String>,
    /// What the person told the AI about this project when it was asked how
    /// each ignored file should reach a worktree. Kept so asking again starts
    /// from what was said the first time
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_hint: Option<String>,
    /// What a new worktree of this project is given of what git does not carry:
    /// the files a line of `.gitignore` matches, and files from anywhere else.
    /// A line with no rule here gets the answer [`crate::worktree::default_how`]
    /// gives, which the settings screen shows beside it
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bring: Vec<BringRule>,
    /// What git does in this project: the branches a commit refuses to land
    /// on, for the folders that have not said otherwise, and what the AI is
    /// told when it writes a commit message, a pull request, an issue, or is
    /// handed a stopped merge or a failed CI run. Absent is the app's own
    /// answer to every one of them
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<GitSpec>,
    /// Whether the project keeps decision records (ADR), and where: the
    /// column beside its folders has an ADR panel only when it does. Absent
    /// is "does not" -- turning it on is somebody's choice, never a guess
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adr: Option<AdrSpec>,
}

/// A project's decision records: whether it keeps them, and the folder inside
/// the repository they are in. The records themselves are files in that
/// folder (see `crate::adr`); nothing about them is kept here
#[derive(Debug, Clone, Deserialize, serde::Serialize, Default, PartialEq, Eq)]
pub struct AdrSpec {
    #[serde(default)]
    pub on: bool,
    /// The folder, inside the repository, with forward slashes. Absent is
    /// [`crate::adr::DEFAULT_DIR`], which the settings show as it is written
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dir: Option<String>,
}

impl AdrSpec {
    /// The folder, when the project keeps records: what the panel reads
    pub fn folder(&self) -> Option<String> {
        if !self.on {
            return None;
        }
        let dir = self.dir.as_deref().map(str::trim).filter(|d| !d.is_empty()).unwrap_or(crate::adr::DEFAULT_DIR);
        crate::adr::clean_dir(dir).filter(|d| !d.is_empty())
    }
}

/// A project's own checkout on a machine that is not this one.
///
/// Every worktree is cut from a checkout that is already there, wherever it
/// is: on this PC the project's own folder, on a server the folder it is
/// checked out in over there, and on a MicroVM the one made for it when the
/// project was first wanted there. A worktree on a MicroVM is a copy of that
/// machine as it is at that moment, so whatever was installed or signed in to
/// on it is there in every worktree cut afterwards
#[derive(Debug, Clone, Deserialize, serde::Serialize, Default, PartialEq, Eq)]
pub struct ProjectHome {
    /// The machine, by its name in `hosts`
    pub host: String,
    /// Where the checkout is over there
    pub at: String,
    /// Where this machine's worktrees go, written the way a project's
    /// placement is (`{origin_folder}` for the checkout over there, or an
    /// absolute path of that machine). Absent is
    /// [`crate::worktree::REMOTE_PLACEMENT`], shown as it is written. A
    /// MicroVM's worktree is a machine of its own and goes beside the checkout
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placement: Option<String>,
    /// For a MicroVM: which one of its machines holds the checkout
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sandbox: Option<String>,
    /// For a MicroVM: what was last run on the checkout's machine to prepare
    /// it -- the AI and the machine setup, as they were written then (see
    /// [`crate::microvm::Preparing::said`]). The settings compare it with
    /// what is written now, and say when the machine has not had it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prepared: Option<String>,
    /// For a MicroVM: whether the checkout's machine was made private (see
    /// `e2b::Asking::private`), as chosen when it was made. Every worktree
    /// copied from it is the same; a machine keeps it for good. Absent on a
    /// checkout made before this was written: unlisted, as every machine was
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private: Option<bool>,
}

impl ProjectSpec {
    /// The checkout on a machine that is not this one, by the machine's name
    pub fn home_on(&self, host: &str) -> Option<&ProjectHome> {
        self.homes.iter().find(|h| h.host == host)
    }
}

/// How one thing reaches a new worktree.
///
/// Either a line of an ignore file -- `pattern`, as written, with the file it
/// is written in as `source` (absent is the project's own `.gitignore`) -- and
/// then it covers everything that line makes git ignore; or `from` a path
/// anywhere on this machine, put at `to` inside the worktree; or a `path`
/// inside the worktree at any depth, written the way an ignore line is, for
/// the places a line can only speak for as part of a whole folder (see
/// `crate::inside`).
#[derive(Debug, Clone, Deserialize, serde::Serialize, Default, PartialEq, Eq)]
pub struct BringRule {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// `copy`, `replace` (copy, then the replacements below), `link`, or `skip`
    #[serde(default)]
    pub how: String,
    /// For `replace`: what is written differently in the copy, in order
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replace: Vec<Replace>,
    /// The id of one of the app's own rules for places inside
    /// (`crate::inside::SHIPPED`) that this entry answers for the project:
    /// a different `how` for it, or, with `dropped`, that the project does
    /// without it. The app's rules themselves are never written here -- only
    /// what the person changed about one -- so a later version's list reaches
    /// everybody (see `crate::inside::effective`)
    #[serde(default, rename = "default", skip_serializing_if = "Option::is_none")]
    pub shipped: Option<String>,
    /// With `shipped`: the project does without that rule of the app's
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dropped: bool,
}

/// Every occurrence of `find` in a copied file becomes `with`.
///
/// With `regex`, `find` is a regular expression in which `^` and `$` are the
/// start and end of each line, and `with` may name its groups as `$1`
#[derive(Debug, Clone, Deserialize, serde::Serialize, Default, PartialEq, Eq)]
pub struct Replace {
    pub find: String,
    #[serde(default)]
    pub with: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub regex: bool,
}

impl BringRule {
    /// Whether this is the rule for that line of that ignore file
    pub fn is_for(&self, source: &str, pattern: &str) -> bool {
        let own = self.source.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or(".gitignore");
        self.pattern.as_deref() == Some(pattern) && own == source
    }
}

/// A git account a desk signs in to a git server with.
///
/// Nothing secret is here. The token is filed under [`git_token_key`], worked
/// out from the desk and this name, so the settings can be read and copied
/// without carrying a credential; an SSH key is named by its path, the way a
/// server tab names its key.
/// One more account of an AI's CLI (`accounts.rs`). Nothing secret is
/// here either: what it is signed in as is in its own folder, written there by
/// the CLI itself
#[derive(Debug, Clone, Deserialize, serde::Serialize, Default, PartialEq, Eq)]
pub struct AiAccountSpec {
    /// Its folder's name, made by the settings page: letters, digits and dashes
    pub id: String,
    /// Which CLI it is an account of, by the command that starts it
    /// (`claude`, `codex`)
    pub cli: String,
    /// What it is called in the pickers
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, serde::Serialize, Default, PartialEq, Eq)]
pub struct GitAccountSpec {
    /// What it is called in the pickers. One word, because it is also part of
    /// the name its token is filed under
    pub name: String,
    /// The server it signs in to. Absent is `github.com`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// `ssh` for an account that signs in with a key file; anything else --
    /// absent included -- is a token over HTTPS
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    /// The user name sent with the token. Absent sends a stand-in, which is
    /// what GitHub expects of a token
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub login: Option<String>,
    /// The private key file, for an `ssh` account
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// The name and email a commit made with this account carries. Absent is
    /// whatever git itself is set to on this machine
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_email: Option<String>,
    /// The owners (users and organisations) whose repositories this account is
    /// for. Only an order: a repository owned by one of these lists this
    /// account first. Nothing is picked because of it
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub owners: Vec<String>,
    /// What it is called on screen, when that is not its name: "for the client",
    /// "the company's". The name stays what tabs and projects choose it by
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// What a git account is chosen as when the choice is "the way git on this
/// PC already signs in": its credential helper, its SSH keys, its name. A
/// real account name is one word of letters, digits, `-` and `_`, so this
/// can never be one
pub const THIS_PC: &str = "@pc";

/// The PC's own git, told which of the GitHub accounts it holds to sign in
/// as: `@pc:octocat`. Needed as soon as it holds two, when git would ask which
/// and nobody is there to answer
pub fn this_pc_as(login: &str) -> String {
    format!("{THIS_PC}:{login}")
}

/// What a written choice says about the PC's own git: `Some(None)` for
/// [`THIS_PC`], `Some(Some(login))` for [`this_pc_as`], None for anything else.
/// A login is a GitHub user name, so one with anything else in it is not one
pub fn pc_choice(written: &str) -> Option<Option<&str>> {
    let written = written.trim();
    if written == THIS_PC {
        return Some(None);
    }
    let login = written.strip_prefix(THIS_PC)?.strip_prefix(':')?;
    let fine = !login.is_empty()
        && login.len() <= 100
        && login.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    fine.then_some(Some(login))
}

/// One of the accounts GitHub CLI (`gh`) is signed in as, chosen by name:
/// `@gh:<host>/<login>`. Not a real account name either, so it can never be
/// mistaken for one
pub const GH_CHOICE: &str = "@gh";

pub fn gh_choice_of(host: &str, login: &str) -> String {
    format!("{GH_CHOICE}:{host}/{login}")
}

/// What a written choice says about GitHub CLI: the host and the login of
/// [`gh_choice_of`], None for anything else
pub fn gh_choice(written: &str) -> Option<(&str, &str)> {
    let rest = written.trim().strip_prefix(GH_CHOICE)?.strip_prefix(':')?;
    let (host, login) = rest.split_once('/')?;
    (crate::pr::plain_name(host) && crate::pr::plain_name(login)).then_some((host, login))
}

/// The GitHub server, which is what an account that names none signs in to
pub const GITHUB_HOST: &str = "github.com";

/// The `method` of a git account that signs in with GitHub CLI's login
pub const GH_METHOD: &str = "gh";

impl GitAccountSpec {
    /// The human name, independent of the stable key projects and secrets use.
    pub fn shown(&self) -> &str {
        self.label.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&self.name)
    }

    pub fn host(&self) -> String {
        self.host
            .as_deref()
            .map(|h| h.trim().trim_end_matches('/').to_ascii_lowercase())
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| GITHUB_HOST.to_string())
    }

    pub fn is_ssh(&self) -> bool {
        self.method.as_deref().is_some_and(|m| m.trim().eq_ignore_ascii_case("ssh"))
    }

    /// Whether this account signs in as whoever GitHub CLI (`gh`) is signed in
    /// as on this PC. Nothing is stored for it: the token is asked of `gh` each
    /// time, so signing in or out there is signing in or out here
    pub fn is_gh(&self) -> bool {
        self.method.as_deref().is_some_and(|m| m.trim().eq_ignore_ascii_case(GH_METHOD))
    }

    /// The token this account signs in over HTTPS with: GitHub CLI's for a gh
    /// account, else the one filed under its name in the secret store. The one
    /// place every reader asks, so a new way of signing in is added once
    pub fn token(&self, look: &dyn Fn(&str) -> Option<String>) -> Option<String> {
        let found = match self.is_gh() {
            true => crate::pr::gh_token(&self.host()),
            false => look(&git_token_key(&self.name)),
        };
        found.map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
    }

    /// What to say when [`Self::token`] has nothing: a gh account is signed in
    /// with `gh`, the rest with a token put in the settings
    pub fn no_token_said(&self) -> String {
        match self.is_gh() {
            true => crate::i18n::tp("err.git.account.gh_signed_out", &[("name", self.shown()), ("host", &self.host())]),
            false => crate::i18n::tp("err.git.account.no_token", &[("name", self.shown())]),
        }
    }

    /// Whether this account says it is for repositories of `owner`
    pub fn serves(&self, owner: &str) -> bool {
        self.owners.iter().any(|o| o.trim().eq_ignore_ascii_case(owner.trim()))
    }
}

/// Where a git account's token is filed: under the account's name, like a
/// provider's key under its, and worked out rather than written down so there
/// is one spelling for the screen that stores it and the program that reads it
pub fn git_token_key(account: &str) -> String {
    format!("git/{account}")
}

/// Which git account something signs in with, as the settings say -- before
/// any secret is read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum GitUse {
    /// Nobody has chosen: git on this PC signs in as it already does
    #[default]
    Unset,
    /// The way git on this PC already signs in, as the GitHub account named
    /// when it holds more than one
    Pc(Option<String>),
    /// One of the accounts GitHub CLI is signed in as, on `host`
    Gh { host: String, login: String },
    /// One of the app's accounts
    Account { spec: GitAccountSpec },
    /// A name that no account answers to any more
    Missing(String),
}

impl GitUse {
    /// What the choice is written as: an account name, [`THIS_PC`], or empty
    pub fn written(&self) -> String {
        match self {
            GitUse::Unset => String::new(),
            GitUse::Pc(None) => THIS_PC.to_string(),
            GitUse::Pc(Some(login)) => this_pc_as(login),
            GitUse::Gh { host, login } => gh_choice_of(host, login),
            GitUse::Account { spec, .. } => spec.name.clone(),
            GitUse::Missing(n) => n.clone(),
        }
    }

    /// Who git signs in as with this choice, in the words the settings show
    /// it in: what a refusal names, so the person knows which account to
    /// look at or choose again
    pub fn who(&self) -> String {
        match self {
            GitUse::Unset | GitUse::Pc(None) => crate::i18n::t("git.who.pc"),
            GitUse::Pc(Some(login)) => crate::i18n::tp("git.who.pc_as", &[("login", login)]),
            GitUse::Gh { login, .. } => crate::i18n::tp("git.who.gh", &[("login", login)]),
            GitUse::Account { spec } => crate::i18n::tp("git.who.account", &[("name", spec.shown())]),
            GitUse::Missing(name) => crate::i18n::tp("git.who.account", &[("name", name)]),
        }
    }

    /// Commit identity and credentials, ready for git.
    ///
    /// `sign_in` is whether what is about to run talks to a server. Nothing
    /// chosen then signs in the way git on this PC already does -- most
    /// people never choose, and their git already works -- while a choice
    /// that no longer exists is refused in words that say where to make a
    /// new one. A commit needs only the name on it, so with nothing chosen it
    /// carries git's own and is handed no credential at all. `look` reads the
    /// secret store
    pub fn to_git(
        &self,
        sign_in: bool,
        look: &dyn Fn(&str) -> Option<String>,
    ) -> Result<crate::git::As, String> {
        match self {
            GitUse::Unset if sign_in => Ok(crate::git::As::default()),
            GitUse::Unset => Ok(crate::git::As::sealed()),
            GitUse::Pc(None) => Ok(crate::git::As::default()),
            GitUse::Pc(Some(login)) => Ok(crate::git::As {
                auth: crate::git::Auth::PcAs { host: GITHUB_HOST.to_string(), login: login.clone() },
                ..Default::default()
            }),
            // GitHub CLI's token for that account, asked of gh each time, so
            // signing in or out there is signing in or out here
            GitUse::Gh { .. } if !sign_in => Ok(crate::git::As::sealed()),
            GitUse::Gh { host, login } => match crate::pr::gh_token_of(host, login) {
                Some(token) => Ok(crate::git::As {
                    auth: crate::git::Auth::Token { host: host.clone(), login: login.clone(), token },
                    account: Some(self.written()),
                    ..Default::default()
                }),
                None => Err(crate::i18n::tp("err.git.gh_gone", &[("login", login), ("host", host)])),
            },
            GitUse::Missing(name) => {
                Err(crate::i18n::tp("err.git.account.missing", &[("name", name)]))
            }
            GitUse::Account { spec } => {
                let some = |v: &Option<String>| {
                    v.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
                };
                let auth = match (sign_in, spec.is_ssh()) {
                    (false, _) => crate::git::Auth::Sealed,
                    (true, true) => {
                        let key = some(&spec.key).unwrap_or_default();
                        if key.is_empty() || !std::path::Path::new(&key).is_file() {
                            return Err(crate::i18n::tp(
                                "err.git.account.no_key",
                                &[("name", spec.shown()), ("path", &key)],
                            ));
                        }
                        crate::git::Auth::Ssh { key: key.into() }
                    }
                    (true, false) => {
                        let token = spec.token(look).ok_or_else(|| spec.no_token_said())?;
                        crate::git::Auth::Token {
                            host: spec.host(),
                            login: some(&spec.login).unwrap_or_else(|| "x-access-token".into()),
                            token,
                        }
                    }
                };
                Ok(crate::git::As {
                    auth,
                    account: Some(spec.shown().to_string()),
                    name: some(&spec.user_name),
                    email: some(&spec.user_email),
                })
            }
        }
    }

    /// How a MicroVM of this project signs in to its git server: the same
    /// account this PC signs in as, handed over as a token the service puts on
    /// the machine's requests (see [`crate::e2b::SignIn`]).
    ///
    /// Worked out without asking anything that can keep somebody waiting: a
    /// token of the app's own is read here, and one git or GitHub CLI holds is
    /// asked for by [`FarSignIn::resolve`], on the thread that makes the
    /// machine. An account that signs in with a key file cannot be handed
    /// over -- a key file is not put on a machine that is not this one -- and
    /// says so in words that point at the fix
    pub fn far(&self, look: &dyn Fn(&str) -> Option<String>) -> Result<FarSignIn, String> {
        match self {
            GitUse::Unset | GitUse::Pc(None) => Ok(FarSignIn::Pc { login: None }),
            GitUse::Pc(Some(login)) => Ok(FarSignIn::Pc { login: Some(login.clone()) }),
            GitUse::Gh { host, login } => Ok(FarSignIn::Gh { host: host.clone(), login: login.clone() }),
            GitUse::Missing(name) => Err(crate::i18n::tp("err.git.account.missing", &[("name", name)])),
            GitUse::Account { spec } if spec.is_ssh() => {
                Err(crate::i18n::tp("err.microvm.key_account", &[("name", spec.shown())]))
            }
            GitUse::Account { spec } => {
                let token = spec.token(look).ok_or_else(|| spec.no_token_said())?;
                let login = spec.login.as_deref().map(str::trim).filter(|l| !l.is_empty()).unwrap_or("x-access-token");
                Ok(FarSignIn::Given(crate::e2b::SignIn {
                    host: spec.host(),
                    login: login.to_string(),
                    token,
                    name: spec.user_name.clone(),
                    email: spec.user_email.clone(),
                }))
            }
        }
    }

    /// The name the pull request watch files a token under: an account, or
    /// [`THIS_PC`] -- which is what nothing chosen signs in as, too. None
    /// where there is nothing to ask with
    pub fn pr_account(&self) -> Option<String> {
        match self {
            GitUse::Unset => Some(THIS_PC.to_string()),
            GitUse::Pc(_) => Some(self.written()),
            GitUse::Gh { host, .. } if host == GITHUB_HOST => Some(self.written()),
            GitUse::Account { spec, .. } if spec.host() == GITHUB_HOST => Some(spec.name.clone()),
            _ => None,
        }
    }
}

/// Where a MicroVM's sign-in to its git server comes from (see
/// [`GitUse::far`]): a token already in hand, or one to ask git or GitHub
/// CLI on this PC for
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum FarSignIn {
    /// Nothing: the machine signs in to nothing, and clones only what anybody
    /// may clone
    #[default]
    Nobody,
    Given(crate::e2b::SignIn),
    /// What git on this PC hands out for GitHub, as the account named when it
    /// holds more than one
    Pc { login: Option<String> },
    /// What GitHub CLI holds for one of its accounts
    Gh { host: String, login: String },
}

impl FarSignIn {
    /// The sign-in itself. Asks git or GitHub CLI when that is where it is, so
    /// it is asked on a thread of its own. Git on this PC holding nothing for
    /// GitHub is no sign-in rather than a failure: a public repository clones
    /// without one, and a private one fails in git's own words over there
    pub fn resolve(&self) -> Result<Option<crate::e2b::SignIn>, String> {
        match self {
            FarSignIn::Nobody => Ok(None),
            FarSignIn::Given(s) => Ok(Some(s.clone())),
            FarSignIn::Pc { login } => match crate::pr::pc_token(login.as_deref()) {
                Ok(token) => Ok(Some(crate::e2b::SignIn {
                    host: GITHUB_HOST.into(),
                    login: login.clone().unwrap_or_else(|| "x-access-token".into()),
                    token,
                    name: None,
                    email: None,
                })),
                Err(crate::pr::PcSignIn::None) => Ok(None),
                Err(crate::pr::PcSignIn::Many(names)) => {
                    Err(crate::i18n::tp("err.microvm.pc_many", &[("names", &names.join(", "))]))
                }
                Err(crate::pr::PcSignIn::Gone(l)) => Err(crate::i18n::tp("err.microvm.pc_gone", &[("login", &l)])),
            },
            FarSignIn::Gh { host, login } => match crate::pr::gh_token_of(host, login) {
                Some(token) => Ok(Some(crate::e2b::SignIn { host: host.clone(), login: login.clone(), token, name: None, email: None })),
                None => Err(crate::i18n::tp("err.git.gh_gone", &[("login", login), ("host", host)])),
            },
        }
    }
}

/// What kind of token a git server's sign-in is, where the token says: a
/// GitHub token begins with what it is. `fine` is a fine-grained personal
/// access token -- one that names the repositories it reaches and ends on a
/// day somebody chose -- and anything else from GitHub is one that reaches
/// every repository its owner can, for as long as nobody takes it back.
/// `unknown` is a token that does not say, from a server that is not GitHub
pub fn token_kind(token: &str) -> &'static str {
    let t = token.trim();
    match () {
        _ if t.starts_with("github_pat_") => "fine",
        _ if t.starts_with("ghp_") => "classic",
        _ if t.starts_with("gho_") => "oauth",
        _ if t.starts_with("ghu_") || t.starts_with("ghs_") => "app",
        _ => "unknown",
    }
}

impl Desk {
    /// A written choice, looked up among this desk's accounts
    pub fn git_use(&self, chosen: Option<&str>) -> GitUse {
        match chosen.map(str::trim).filter(|c| !c.is_empty()) {
            None => GitUse::Unset,
            Some(written) if pc_choice(written).is_some() => {
                GitUse::Pc(pc_choice(written).flatten().map(str::to_string))
            }
            Some(written) if gh_choice(written).is_some() => {
                let (host, login) = gh_choice(written).unwrap_or_default();
                GitUse::Gh { host: host.to_string(), login: login.to_string() }
            }
            Some(name) => match self.git_accounts.iter().find(|a| a.name == name) {
                Some(spec) => GitUse::Account { spec: spec.clone() },
                None => GitUse::Missing(name.to_string()),
            },
        }
    }

    /// The account a folder's project chose, with the project's name
    pub fn git_use_of_folder(&self, cwd: &std::path::Path) -> (GitUse, Option<String>) {
        match self.project_of(cwd) {
            Some(p) => (self.git_use(p.git_account.as_deref()), Some(p.name.clone())),
            None => (GitUse::Unset, None),
        }
    }

    /// The account a tab signs in as: its own choice when it made one, else
    /// the one its folder's project chose.
    ///
    /// Asked in one place because more than one thing in a tab signs in -- the
    /// git column beside it, and a git the person types in the terminal -- and
    /// two of them working out the answer separately is two answers
    pub fn git_use_here(&self, chosen: Option<&str>, cwd: Option<&std::path::Path>) -> GitUse {
        match (chosen, cwd) {
            (None, Some(cwd)) => self.git_use_of_folder(cwd).0,
            (chosen, _) => self.git_use(chosen),
        }
    }
}

/// A desk's accounts in the order to offer them for a repository of `owner`
/// on `host`: the ones that say they are for it first, then the rest of that
/// server's, then the others, each group as written. Each with whether it says
/// it is for this repository
pub fn git_accounts_for(
    accounts: &[GitAccountSpec],
    host: Option<&str>,
    owner: Option<&str>,
) -> Vec<(GitAccountSpec, bool)> {
    let mut list: Vec<(usize, GitAccountSpec, bool)> = accounts
        .iter()
        .map(|a| {
            let same_host = host.is_none_or(|h| a.host() == h.to_ascii_lowercase());
            let fits = same_host && owner.is_some_and(|o| a.serves(o));
            let rank = match (fits, same_host) {
                (true, _) => 0,
                (false, true) => 1,
                (false, false) => 2,
            };
            (rank, a.clone(), fits)
        })
        .collect();
    list.sort_by_key(|(rank, ..)| *rank);
    list.into_iter().map(|(_, a, fits)| (a, fits)).collect()
}

impl Desk {
    /// The project one of this desk's folders belongs to.
    ///
    /// Asked of a desk, never of the whole file: the same repository can be a
    /// project in the work desk and another in the personal one, each with its
    /// own setup, and a setting changed from one must not reach the other. By
    /// what the folder wrote down, and failing that by which of this desk's
    /// projects has its own checkout in the same repository.
    pub fn project_of(&self, cwd: &std::path::Path) -> Option<&ProjectSpec> {
        let named = self.folder_named(cwd).and_then(|f| f.project.as_deref());
        project_among(&self.projects, named, Some(&crate::uistate::place_of(cwd).1))
    }

    /// What git does in the project one of this desk's folders belongs to:
    /// the project's own answer, or the app's for a folder in no project, or
    /// in one that has said nothing. Asked wherever an AI is about to write
    /// for a repository -- the commit message, a pull request, a stopped
    /// merge, a failed CI run -- so every one of them reads the same page
    pub fn git_of(&self, cwd: &std::path::Path) -> GitSpec {
        self.project_of(cwd).and_then(|p| p.git.clone()).unwrap_or_default()
    }

    /// The same, for a project named rather than stood in: what the issue
    /// list knows, which is the project's name and no folder
    pub fn git_of_project(&self, name: &str) -> GitSpec {
        project_among(&self.projects, Some(name), None).and_then(|p| p.git.clone()).unwrap_or_default()
    }
}

/// The project a folder is in, among `projects`: the one it names, and
/// failing a name, the one whose own checkout is in the same repository as
/// `cwd`. Asked while the desk is still being put together as well as of the
/// finished desk, so it is a function of the list rather than of the desk.
///
/// A name is answered without touching the disk. The repository is two file
/// reads (see [`crate::repo::family_of`]), which is why folders made by this
/// app write the name down and the reads are for the ones written by hand
pub fn project_among<'a>(
    projects: &'a [ProjectSpec],
    named: Option<&str>,
    cwd: Option<&std::path::Path>,
) -> Option<&'a ProjectSpec> {
    if let Some(name) = named.map(str::trim).filter(|p| !p.is_empty()) {
        return projects.iter().find(|p| p.name == name);
    }
    let family = crate::repo::family_of(cwd?)?;
    projects.iter().find(|p| {
        p.at
            .as_deref()
            .map(std::path::Path::new)
            .and_then(crate::repo::family_of)
            .is_some_and(|f| f == family)
    })
}

impl Config {
    /// The project a folder belongs to, on the desk identified by `desk_id`.
    /// Without a desk, only an unambiguous owner can answer.
    pub fn project_of(&self, desk_id: Option<&str>, cwd: &std::path::Path) -> Option<ProjectSpec> {
        let (desks, _) = self.resolve_desks();
        let mut matching = desks.iter().filter(|d| match desk_id {
            Some(id) => d.uid == id || (!is_tab_uid(id) && d.id == id),
            None => d.folder_named(cwd).is_some(),
        });
        let here = matching.next()?;
        if matching.next().is_some() { return None; }
        here.project_of(cwd).cloned()
    }
}

/// A machine that is not this one, and can hold work of its own.
///
/// Named once and referred to by that name everywhere else, because the same
/// machine is the same machine whichever folder is asking -- and because a
/// person who changes a port should change it in one place. What is not here
/// is the password: a credential lives in the secrets file under a name of its
/// own, and this holds the name.
#[derive(Debug, Clone, Deserialize, serde::Serialize, Default, PartialEq, Eq)]
pub struct HostSpec {
    /// What this machine is called in the picker. Its own, not the address:
    /// two accounts on one server are two entries
    pub name: String,
    /// Where it is, written the way the world writes it: `ssh://me@host:22`.
    /// Empty for a MicroVM, which has no address until it is made
    #[serde(default)]
    pub at: String,
    // Where a project is checked out over there, and where its worktrees go,
    // are the project's (`ProjectSpec::homes`): one machine holds many
    // projects, each with its own checkout
    /// What kind of machine it is: `ssh` for one that is already there, `e2b`
    /// for a MicroVM, made when it is wanted. Absent is `ssh`, because that
    /// is what a machine with an address written down is
    #[serde(default)]
    pub kind: Option<String>,
    /// For a MicroVM: the image it is made from
    #[serde(default)]
    pub template: Option<String>,
    /// For a MicroVM: how many minutes it runs untouched before it is paused.
    /// Paused, it keeps everything and costs no time; a request to one of its
    /// addresses, or opening it again, starts it where it stopped
    #[serde(default)]
    pub minutes: Option<u32>,
    /// The key file it signs in with (`~/.ssh/id_ed25519`). Absent means the
    /// password stored under the machine's name
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// For a server: seconds between the packets that keep a quiet connection
    /// from being cut on the way, and that find one cut without a word -- a
    /// router that forgot it, this PC asleep -- so its terminals are started
    /// again rather than left frozen. 0 sends none. Absent is
    /// [`SSH_KEEPALIVE`], written into the entry's form as it is
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keepalive: Option<u64>,
    /// For a MicroVM: which one of its machines this is -- the one a folder
    /// is on, filled in from that folder (`FolderConfig::sandbox`) or from a
    /// project's checkout (`ProjectHome::sandbox`). Never written: the entry
    /// in the settings names a kind of machine, and a folder names one of them
    #[serde(skip)]
    pub instance: Option<String>,
    /// What this machine's AIs do when the app goes: keep running, and for
    /// how long, or stop with it (far-keep plan §4.3). Absent: the person
    /// has not been asked, and they stop with it, as they always have
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub away: Option<Away>,
}

/// A server version this PC was paired with (far-keep plan §6.1)
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, serde::Serialize)]
pub struct BoardSpec {
    /// What it is called here
    pub name: String,
    /// Where its board is, without any key: `https://vps1.example.ts.net:8787`
    pub url: String,
}

/// The name in the secrets the key a server version handed this PC is kept
/// under
pub fn board_key(name: &str) -> String {
    format!("board/{}/key", name.trim())
}

/// What a machine's AIs do while the app is away (far-keep plan §4.3). Three
/// states, written as words, and no number that means one of them: a 0 read
/// as "stop" by one reader and as "no limit" by another does the opposite of
/// what was chosen.
///
/// Written `"stop"`, `{"minutes": 480}` or `"always"`
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Away {
    /// They stop when the app goes
    Stop,
    /// They go on for this many minutes after the app went, then stop
    Minutes(u32),
    /// They go on for as long as they run. A server only: nothing keeps a
    /// MicroVM up once the app has gone
    Always,
}

impl Away {
    /// Whether the AIs go on once the app went
    pub fn keeps(self) -> bool {
        !matches!(self, Self::Stop)
    }

    /// As the bridge's resident process reads it (`farterms::Away`)
    pub fn on_the_line(self) -> serde_json::Value {
        match self {
            Self::Stop => serde_json::json!("stop"),
            Self::Minutes(m) => serde_json::json!({ "seconds": u64::from(m) * 60 }),
            Self::Always => serde_json::json!("always"),
        }
    }
}

/// How many minutes a MicroVM runs untouched when its entry does not say:
/// written into the entry's form as it is, never assumed behind it
pub const MICROVM_MINUTES: u32 = 30;

/// What a MicroVM is made from when its entry does not say: the service's own
/// plain image, written into the entry's form as it is
pub const MICROVM_TEMPLATE: &str = "base";

/// Seconds between a server's keepalive packets when its entry does not say:
/// written into the entry's form as it is, and into an entry added from the
/// board. Three unanswered ones are a connection that is gone
pub const SSH_KEEPALIVE: u64 = 30;

/// What a person calls a server, so that production can be told from staging
/// without reading an address.
///
/// Only the person knows which server is production, so nothing here is
/// guessed: not from the address, and not from the words in the name either --
/// "prod" is not asked to mean anything, and a server called "Kunden" is as
/// careful as one called "Production" when the box is ticked.
///
/// Held against the server rather than a tab (`Config::server_marks`, keyed by
/// [`crate::ssh::Spec::machine`]), because a terminal and a file panel on the
/// same machine are two tabs and one server. Named on one of them, it is worn
/// by both -- a mark that has to be given twice is a mark one of them is
/// missing, and the one missing it is the one nobody is looking out for.
#[derive(Debug, Clone, Deserialize, serde::Serialize, Default, PartialEq, Eq)]
pub struct ServerMark {
    /// "Production", "Staging". Without one there is no mark at all: a colour
    /// on its own says nothing to someone seeing it for the first time, or to
    /// someone who cannot tell the colours apart
    #[serde(default)]
    pub name: String,
    /// `#rrggbb`. Absent means one worked out from the name, the way a project
    /// that nobody coloured still has a colour
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Whether something that cannot be undone on this server waits for its
    /// name to be typed, rather than for a button alone
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub careful: bool,
}

/// The signs that a project is read where it stands by something already
/// running, so its worktrees have to stand beside it to be read at all.
///
/// Two kinds, because the signs come in two kinds: a file the server looks
/// for (`.htaccess`), and the name of a folder servers are pointed at
/// (`htdocs`). A list left empty looks for nothing of that kind
#[derive(Debug, Clone, Deserialize, serde::Serialize, PartialEq, Eq)]
pub struct HostMarkers {
    /// File names looked for in the checkout and in the folders directly in it
    #[serde(default)]
    pub files: Vec<String>,
    /// Folder names looked for among the parts of the checkout's own path
    #[serde(default)]
    pub paths: Vec<String>,
}

impl Default for HostMarkers {
    fn default() -> Self {
        let own = |list: &[&str]| list.iter().map(|s| s.to_string()).collect();
        HostMarkers {
            files: own(&[".htaccess", "web.config", "index.php", "wp-config.php"]),
            paths: own(&["htdocs", "www", "wwwroot", "public_html"]),
        }
    }
}

impl HostSpec {
    /// Whether this machine has to be asked for before anything can run on it.
    pub fn is_made(&self) -> bool {
        self.kind.as_deref().map(str::trim).unwrap_or("ssh").eq_ignore_ascii_case("e2b")
    }

    /// What this machine's AIs do while the app is away, as far as it can be
    /// carried out. Two values the settings screen never writes are not: a
    /// set time of no minutes, and "always" on a MicroVM, which nothing keeps
    /// up once the app has gone (far-keep plan §5). Either is taken as
    /// stopping them -- the one choice that leaves nothing running that the
    /// person did not mean to -- and said in the log
    pub fn away_now(&self) -> Option<Away> {
        let away = self.away?;
        let bad = matches!(away, Away::Minutes(0)) || (away == Away::Always && self.is_made());
        if bad {
            crate::append_hook_log(&format!("host {}: away {away:?} cannot be carried out; its AIs stop with the app", self.name));
            return Some(Away::Stop);
        }
        Some(away)
    }

    /// The same entry, naming one of its machines
    pub fn with_instance(&self, id: Option<&str>) -> HostSpec {
        HostSpec {
            instance: id.map(str::trim).filter(|i| !i.is_empty()).map(str::to_string),
            ..self.clone()
        }
    }

    /// For a MicroVM: how many minutes it runs untouched before it is paused
    pub fn minutes_or_default(&self) -> u32 {
        self.minutes.filter(|m| *m > 0).unwrap_or(MICROVM_MINUTES)
    }

    /// For a MicroVM: the image it is made from
    pub fn template_or_default(&self) -> &str {
        self.template.as_deref().map(str::trim).filter(|t| !t.is_empty()).unwrap_or(MICROVM_TEMPLATE)
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Config {
    // The projects are not here: each desk keeps its own (`DeskConfig::projects`)
    /// Machines that are not this one. Empty on every install until somebody
    /// adds one, and the picker says "this PC" and nothing else until then
    #[serde(default)]
    pub hosts: Vec<HostSpec>,
    /// The server versions this PC was paired with, each opened in a window
    /// of its own (far-keep plan §6.1). The key each was handed is in the
    /// secrets (`board_key`), never here
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boards: Vec<BoardSpec>,
    /// List of desks (projects). Switched between like virtual desktops
    #[serde(default)]
    pub desks: Vec<DeskSpec>,
    /// Working folders written directly when desks are not used
    #[serde(default)]
    pub folders: Vec<FolderConfig>,
    /// Tabs written directly here, the way they were before folders existed.
    ///
    /// Kept because a settings file outlives the version that wrote it. When
    /// this shape stopped being read, every tab in a file from the older
    /// version stopped existing -- no error, no warning, a desk that
    /// simply opened empty. Reading them and folding them into the first
    /// folder is what upgrading should have done in the first place.
    #[serde(default)]
    pub tabs: Vec<TabConfig>,

    /// The colour chosen for a project, against the folder git shares between
    /// its branches. Nothing here means every project still has a colour --
    /// one worked out from its own name -- so this only ever holds answers
    /// somebody actually gave
    #[serde(default)]
    pub folder_colors: std::collections::HashMap<String, String>,
    /// What each server is called and how careful to be with it, by the
    /// machine it is ([`crate::ssh::Spec::machine`]). Only servers somebody
    /// named are here
    #[serde(default)]
    pub server_marks: std::collections::HashMap<String, ServerMark>,
    /// Global automation shared by everything (e.g. "scripts/common" or "scripts/hooks.lua")
    #[serde(default)]
    pub automation: Option<String>,
    #[serde(default)]
    pub lua: Option<String>,
    /// Max depth of the auto-forward chain (default 10).
    /// Incremented by 1 each time it auto-forwards between tabs; reset to 0 by manual human input
    #[serde(default)]
    pub max_chain: Option<u32>,
    /// Whether automation may switch which tab is on screen (default: yes).
    ///
    /// Only `shikisha.show()` ever moves the view; handing work to a tab does not.
    /// This is the person's answer to that request — see main::ViewMove
    pub auto_switch: Option<bool>,
    /// Whether to start from the last-opened desk (default: yes)
    pub restore_desk: Option<bool>,
    /// Whether "Delete completely" on a worktree in the list asks first
    /// (default: yes). Turned off from the question itself, with "Don't show
    /// this again", and on again under Basic
    pub confirm_worktree_delete: Option<bool>,
    /// What tells a project that is served where it stands -- by a web server,
    /// or by another program that reads its files from that folder -- from one
    /// that is not. Absent is [`HostMarkers::default`]; somebody whose project
    /// is told wrong edits the lists instead of living with the guess. Only
    /// ever a proposal: a project found to be one is offered a place beside
    /// its checkout when its rules are set, and has it only once that is
    /// written down (see [`crate::worktree::Placement::of`])
    pub host_markers: Option<HostMarkers>,
    /// Whether the window's ✕ puts the program away in the notification area
    /// rather than quitting (default: yes). Put away, the tabs go on working
    /// and the phone stays connected; the icon's menu is where quitting is
    pub resident: Option<bool>,
    /// Whether this PC's terminals are held by a resident process of their
    /// own, so that what runs in them goes on when the app is quit, updated,
    /// or gone in a crash, and the app finds them again when it starts
    /// (the local-keeper plan). Unset is "yes", and shown as "yes" (the
    /// settings write only a "no"); it applies to tabs opened after it is set.
    /// A tab whose terminal the resident process already holds goes back to
    /// it whatever this says: the setting decides where new ones start
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_terminals: Option<bool>,
    /// When to keep this PC from going to sleep: "off" (the default), "ai"
    /// while an AI tab is working on a turn, "always" while this program
    /// runs (see [`crate::awake`]). What a closed lid does stays Windows's
    pub stay_awake: Option<String>,
    /// Whether the window and the runtime run as two programs (default: no).
    ///
    /// Together, they fail together: nearly all the memory is the window's
    /// browser engine, and an allocation that cannot be met ends the process
    /// holding every conversation as well. Apart, the window can be taken --
    /// killed for its memory, gone in a crash -- and the work goes on while a
    /// new one is put over it.
    ///
    /// The cost is a second process and a board served on this machine's own
    /// loopback for the window to reach. Nothing is put on the network by it:
    /// remote access is a separate setting and goes on saying what it says
    pub split: Option<bool>,
    /// Whether to show how much of an AI subscription's 5-hour and 7-day
    /// allowance is used, while a tab of that AI is in view (default: yes).
    /// Claude's is asked of Claude's service with the sign-in Claude Code
    /// keeps on this PC; Codex's is read off the records Codex keeps on this
    /// PC (see `limits`). Nothing is asked on a machine with no such sign-in.
    ///
    /// Written `claude_usage` in the file: the setting began as Claude's
    /// alone, and a file that already turned it off must go on turning off
    /// both. A second key would let the two disagree
    #[serde(rename = "claude_usage")]
    pub ai_usage: Option<bool>,
    /// Whether to look, at start and once a day, for a newer published
    /// version (default: yes). Looking is all it does: one request for the
    /// newest version number. Installing is a button on the settings screen
    pub update_check: Option<bool>,
    /// Whether to overlay the browser on the terminal (default: overlay).
    /// Turning it off makes it a standalone window you can move yourself, but it no longer feels like a tab
    pub browser_overlay: Option<bool>,
    /// Wait time (ms) before a response is considered finished.
    /// If the profile specifies its own value, that takes priority
    pub done_confirm_ms: Option<u64>,
    /// How often, in seconds, automation is told again that a tab is still
    /// working. 0 or unset means never (the default).
    ///
    /// A tab that has been working for twenty minutes without a word is either
    /// thinking hard or hung, and nothing in this app can tell those apart --
    /// but the automation watching it can, because it knows what it asked for.
    /// It is only ever asked again about a tab it was already told about, and
    /// never about one waiting on a person.
    ///
    /// Off by default, and generously set when on: cutting a long think short
    /// is the expensive mistake here, not noticing a hang a minute late.
    pub busy_repeat_sec: Option<u64>,
    /// Whether a program running in a tab may put text on the Windows
    /// clipboard (default: yes).
    ///
    /// This is how tmux, Neovim, fzf and most full-screen tools copy: they do
    /// not call any Windows API -- they cannot, over ssh -- they write the text
    /// into the terminal and let the terminal do it. With this off, copying
    /// inside those tools silently does nothing.
    ///
    /// Reading is never allowed, and there is no setting for it: a program that
    /// could read the clipboard could read whatever was copied last, from
    /// anywhere, including the far end of an ssh session.
    pub tui_clipboard: Option<bool>,
    /// What a plain press on an address or a file path in a terminal does:
    /// omitted shows what can be done with it, `straight` does the first of those
    /// at once, `off` leaves the press to the terminal. Ctrl+press always
    /// does the first, whatever this says
    pub terminal_links: Option<String>,
    /// Width of the left tab bar, in pixels, or 0 when it is put away. Omitted
    /// means the built-in width. Dragging the bar's edge writes it back here,
    /// which is how it survives a restart.
    ///
    /// It used to be counted in terminal columns, from the days when the app
    /// drew the bar itself out of characters. The window has been drawing it
    /// for a long time now, and through all of that the number did nothing at
    /// all -- the bar was a fixed width in the stylesheet and never asked.
    #[serde(default)]
    pub tab_bar_width: Option<u16>,
    /// Width of the right-hand panel column, in pixels, or 0 when it is put
    /// away. Omitted means put away: a column nobody has opened yet takes
    /// nothing from the terminal, which is the part of the window the work is
    /// actually in.
    #[serde(default)]
    pub side_bar_width: Option<u16>,
    /// The panel last chosen in that column for each kind of tab in front
    /// (`browser`, `ai`, `term`), so the next start opens each on what was
    /// being looked at. Missing means the first panel the kind has
    #[serde(default)]
    pub side_panels: Option<std::collections::BTreeMap<String, String>>,
    // Where notifications go, the automation doors, who may run what, and
    // what git does are not here: each belongs to a desk (see `DeskConfig`),
    // whole, with nothing of the app's underneath. An app answer a desk
    // inherits until somebody unticks it is the one that sends work's code to
    // a personal account on the day nobody thought to look. The AIs are the
    // exception, on purpose: one list of connections, one assistant AI, one
    // deciding AI and one set of agreements for the whole app, so that there
    // is one place to look and one road for every question that asks an AI
    /// Load secrets from a separate file (e.g. "secrets.json")
    #[serde(default)]
    pub secrets: Option<String>,
    /// The assistant AI ("claude" / "codex" / "gemini"): the one every
    /// question this program asks goes to, and what a new AI tab runs.
    /// Uses whichever is found if empty
    #[serde(default)]
    pub ai_engine: Option<String>,
    /// The deciding AI: what picks the next move on a page driven in plain
    /// words, and what answers `ai_choose` when the script names nothing. A
    /// `<connection>/<model>` name of one of the connections below, or an
    /// installed AI (`@claude/haiku`). Unset is the assistant AI above
    #[serde(default)]
    pub decide_ai: Option<String>,
    /// Model connections (OpenAI-compatible APIs, and decision services):
    /// name -> {base_url, api_key, ...}. A `model <name>/<model>` tab and
    /// every setting that names a model look the name up here, and nowhere
    /// else -- the account behind a connection is billed for the work and
    /// handed the words
    #[serde(default)]
    pub providers: std::collections::HashMap<String, ProviderSpec>,
    /// The git accounts this app signs in with, the same on every desk. Which
    /// one a git tab or a project uses is chosen on that tab or project; their
    /// tokens are in the secret store (see [`git_token_key`])
    #[serde(default)]
    pub git_accounts: Vec<GitAccountSpec>,
    /// Further accounts of an AI's CLI on this PC, each a settings folder of
    /// its own (see `accounts.rs`). Which one an AI tab runs as is chosen on
    /// the tab; a tab that chooses none runs as the CLI is signed in anyway
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ai_accounts: Vec<AiAccountSpec>,
    /// What the sign-ins this PC holds are called on screen, by the choice
    /// that names them: `@pc:<login>` for one of git's, `@gh:<host>/<login>`
    /// for one of GitHub CLI's. Neither program has a name for its accounts
    /// beyond the login, and a person telling two apart wants "for the client"
    #[serde(default, skip_serializing_if = "std::collections::HashMap::is_empty")]
    pub sign_in_labels: std::collections::HashMap<String, String>,
    /// What the person agreed to send out, per AI: the connection's name, or
    /// an installed AI's (`@claude`), -> the kinds agreed to
    /// ([`CONSENT_PAGES`], [`CONSENT_PICTURES`]). Written by the settings
    /// screen and by the question asked in place, which are one setting
    #[serde(default)]
    pub agreed: std::collections::BTreeMap<String, Vec<String>>,
    /// Each AI CLI's hook, as the person answered the question about it, by
    /// the CLI's name: [`HOOK_ON`] -- put it in, and keep it right at every
    /// start -- or [`HOOK_OFF`] -- leave that CLI's settings alone. A CLI not
    /// named here has not been asked, and is asked at the next start
    /// (`agenthook::unasked`). Written by that question and by the settings
    /// screen's buttons, which are one setting
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub agent_hooks: std::collections::BTreeMap<String, String>,
    /// Whether a new worktree of a project an AI CLI trusts is written into
    /// that CLI's own file as trusted too, so it does not ask again
    /// (`aitrust`), by the CLI's name: [`crate::aitrust::ON`] or
    /// [`crate::aitrust::OFF`]. A CLI not named here has not been asked, and
    /// is asked on the board the first time it would matter. Written by that
    /// question and by the settings screen's buttons, which are one setting
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub worktree_trust: std::collections::BTreeMap<String, String>,
    /// What a folder runs when nothing else is said: `powershell` (also what
    /// absent means), `cmd` or `gitbash`
    #[serde(default)]
    pub default_shell: Option<String>,
    /// Yolo mode: a new AI tab starts with its CLI's "act without asking" flag
    /// already ticked (see `tab::bypass_flag`). Only where a tab starts --
    /// the flag is written into that tab's command, visible and removable
    /// there, and nothing already written is changed. Asked by the first-start
    /// setup, kept under Basic
    #[serde(default)]
    pub yolo: bool,
    /// The machines (their entries' names) a person agreed to put the bridge
    /// on (`farlink`): only these ever get it. Taking a machine off this
    /// list takes the bridge off it
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bridges: Vec<String>,
    /// The machines a person said not to put the bridge on: unticked on the
    /// form, or "do not put it" when asked. A machine on neither list was
    /// added before the form had the box, and is asked once (`save_bridge`)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bridges_declined: Vec<String>,
    /// The person's answers about the AI CLIs' hooks on other machines: the
    /// machine's entry name -> the CLI's name -> [`HOOK_ON`] / [`HOOK_OFF`].
    /// Nothing is written into a CLI's settings on a machine without "on"
    /// here, and "off" takes this app's entries out the next time the machine
    /// is reached (`agenthook::far_look`)
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub far_hooks: std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
    /// What writes the automatic names, and the branch names that follow them
    /// ("claude", "codex", "gemini", or `model <connection>/<model>`). Unset
    /// is the assistant AI above. A desk may name another
    /// ([`DeskSpec::summary_ai`])
    #[serde(default)]
    pub summary_ai: Option<String>,
    /// Whether that AI is asked on the smallest model it has, which is what
    /// makes a name cost a fraction of an answer. Absent is yes.
    ///
    /// Off only helps where the small model writes names nobody recognises:
    /// everything else about the asking (no tools, no thinking, no memory of
    /// it afterwards) stays as it is, because none of that is a choice a
    /// person has a reason to make twice
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_small_model: Option<bool>,
    /// Keys that work from any program, by what they open (see
    /// `hotkeys::ACTIONS`): "Alt+Shift+X". Only what was changed is written;
    /// one not written at all has its key out of the box
    /// (`hotkeys::defaults`), written empty it has none
    #[serde(default)]
    pub hotkeys: std::collections::BTreeMap<String, String>,
    /// Remote UI viewable from a phone etc. Disabled by default.
    ///
    /// App-wide, and deliberately so. Every part of it describes one server on
    /// one machine -- an address, a port, one pairing with one phone -- and
    /// there is no reading of it under which a desk would want a different
    /// answer. What a phone can then DO is a different question, and that one is
    /// already the desk's: a touch arrives as the same intent a click does,
    /// and is held to the table and the doors of the desk on screen (see
    /// [`DeskSpec::automation_permissions`]).
    ///
    /// "Do not show this desk on a phone at all" was asked and answered: no.
    /// The person at the keyboard and the person holding the phone are the same
    /// person, so there is nothing for a curtain to keep from anybody -- and it
    /// would cost a screen of its own, since one saying "disconnected" when the
    /// truth is "this one is not shown here" is worse than not having it. The
    /// phone is this person's second window, never a guest's
    #[serde(default)]
    pub remote: RemoteSpec,
    /// Who may drive this app from outside, over its named pipe. The default
    /// is the processes this app started and nothing else — see api.rs
    ///
    /// App-wide for the same reason: there is one pipe, and it belongs to the
    /// process. Splitting the setting would not split the pipe, and a second
    /// per-desk switch would only be a second place to read one answer
    /// from. What a call may actually do is already the desk's -- the key
    /// names the tab, [`crate::runtime::subject_of`] turns that into who is
    /// calling, and the answer comes from the desk on screen. A key naming
    /// a tab that is not in it is nobody, and is answered as an AI: the side
    /// that cannot do harm if the guess is wrong
    #[serde(default)]
    pub external_api: crate::api::ApiSpec,
    /// How the terminal is drawn
    #[serde(default)]
    pub appearance: Appearance,
    #[serde(default)]
    pub keys: KeyBinds,
    /// Bounds for files pasted/attached into the sub-input bar (saved beside the tab)
    #[serde(default)]
    pub attach: AttachSpec,
    /// Quick actions shown in the sub-input bar. Each inserts text (beginner) or,
    /// when `lua` is set, runs Lua (advanced).
    #[serde(default)]
    pub actions: Vec<ActionSpec>,
    /// The quick commands: buttons on pages of a grid, each handing the tab in
    /// view a command or a prompt (see `quick.rs`). App-wide, like the keys:
    /// they are this person's habits, and a secret they name is looked up in
    /// the desk on screen when one is pressed
    #[serde(default)]
    pub quick_commands: crate::quick::QuickSpec,
    /// Prompts handed to an AI at a time (see `routine.rs`). App-wide, like
    /// the quick commands; each one names the desk and the folder it runs in
    #[serde(default, deserialize_with = "crate::routine::lenient")]
    pub routines: Vec<crate::routine::Routine>,
    /// Bounds and stall behavior for work handed to other tabs (`ask_tab`) and
    /// for pages driven from words (🗣).
    #[serde(default)]
    pub operate: OperateSpec,
    /// AIs conferring: the short lines said beside each ask, shown as a chat
    /// in the conversation panel (`convo::confer`)
    #[serde(default)]
    pub confer: ConferSpec,
    /// Display language ("ja" etc). Follows the OS setting if omitted
    #[serde(default)]
    pub language: Option<String>,
    /// Where the browser (WebView2) stores its data. Holds cache and login state.
    ///   "local" (default) ... each PC's %LOCALAPPDATA% (not Drive-synced, lightweight)
    ///   "portable"         ... data\webview2 beside the app (shared across PCs via Drive, logins shared too)
    ///   anything else      ... used as an absolute path
    #[serde(default)]
    pub browser_data: Option<String>,
    /// Where a page opened by automation is drawn, for a runtime that has a
    /// device connected to it: `"here"` (this machine, the default -- watchable
    /// from anywhere, and works with nobody connected) or `"there"` (the
    /// connected device's own browser, which is immediate but needs somebody
    /// present). Either way the page reaches the network through this machine
    pub browser_draw: Option<String>,
    /// What the browser calls itself when it asks a site for a page.
    ///
    /// Empty means the engine's own, which is Edge's, word for word — this is
    /// a real Chromium and it says so. Some sites keep a list of the browsers
    /// they will hand a sign-in page to, and answer everything else with
    /// "this browser may not be secure"; naming a browser they know is the
    /// only way past that. Applies to pages opened after it is set
    #[serde(default)]
    pub user_agent: Option<String>,
    /// Auxiliary key row for the relay screen (phone remote control). Listed left to right.
    /// Usable names: esc tab space enter backspace delete
    ///   left up down right home end pageup pagedown
    ///   f1-f12 ctrl alt (ctrl/alt are fixed toggles).
    /// Uses cast_keys_default() when omitted
    #[serde(default)]
    pub cast_keys: Option<Vec<String>>,
}

/// Connection info for a model API: an OpenAI-compatible conversation (DeepSeek cloud /
/// Ollama local / OpenRouter / Azure etc), or a decision endpoint (see `speaks`).
/// Two orthogonal axes -- "connection (base_url + auth)" x "model name" -- let cloud/local and model kind vary independently
#[derive(Debug, Clone, Deserialize, Default)]
pub struct ProviderSpec {
    /// OpenAI-compatible base URL (e.g. https://api.deepseek.com/v1, http://localhost:11434/v1).
    /// Full paths/queries such as Azure's are used as-is
    #[serde(default)]
    pub base_url: String,
    /// Auth key. "@name" refers to a token in secrets.json's tokens (a literal value also works).
    /// Becomes an Authorization: Bearer <resolved value> header when headers is not specified.
    /// Can be omitted where not needed, e.g. local (Ollama)
    #[serde(default)]
    pub api_key: Option<String>,
    /// Explicit outgoing headers (for Azure's `api-key` or a custom gateway). Values also support
    /// "@name" secrets references. When given, the default api_key Bearer header is not sent -- these are sent instead
    #[serde(default)]
    pub headers: std::collections::HashMap<String, String>,
    /// How long to wait for a whole reply, in seconds. **0 waits as long as it
    /// takes.** Left out, `PROVIDER_TIMEOUT_DEFAULT_SEC` applies.
    ///
    /// The reply is asked for in one piece, so this covers everything the far
    /// end does: loading the model, thinking, and writing the answer. A cloud
    /// API is done in seconds and wants a short leash — a limit is the only
    /// thing that tells "still working" apart from "never coming back". A model
    /// on the machine next door is a different animal: a 27B thinking model
    /// took 320 seconds to answer "just say OK", most of it thinking, and a
    /// fixed 180 meant it could never once finish. Which of the two this is, is
    /// not something the app can know — so it is asked.
    #[serde(default)]
    pub timeout_sec: Option<u64>,
    /// What language this endpoint speaks.
    ///
    /// `"chat"` (the default) is the usual one: a conversation in, written
    /// words out. `"choice"` is a different kind of service altogether --
    /// it is handed a state and a list of the answers that are allowed,
    /// and returns which one, with how sure it is. It cannot write prose
    /// and is not asked to; what it buys is an answer in a fraction of the
    /// time, which is what makes driving a page at a person's pace possible.
    ///
    /// Named by what it does rather than by whose it is, because the
    /// endpoint is typed in by hand and more than one company will answer
    /// this shape before long
    #[serde(default)]
    pub speaks: Option<String>,
    /// For a service that decides (`speaks: "choice"`): the most choices it
    /// takes in one question. Left out, [`DEFAULT_MAX_CHOICES`]. A question
    /// with more is asked in heats and a final (bridge.rs, choose_in_rounds).
    /// A setting rather than a number in the code because it is the
    /// service's to change, and a raised limit means fewer rounds
    #[serde(default)]
    pub max_choices: Option<usize>,
    /// Which API a conversation is held over: [`API_CHAT_COMPLETIONS`] (the
    /// default, OpenAI's Chat Completions), [`API_MESSAGES`] (Anthropic's
    /// Messages) or [`API_RESPONSES`] (OpenAI's Responses). Many services
    /// answer more than one under the same base URL; this is the one the
    /// app's own model tabs and `ai_text` use. Only for `speaks: "chat"`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api: Option<String>,
    /// How many tokens the model this connection is used with holds in one
    /// conversation, for an AI's CLI pointed at it ([`crate::aiconn`]): told
    /// it, the CLI knows when to fold a long conversation up. Absent, the
    /// CLI goes by what it assumes of a model it does not know
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_tokens: Option<u64>,
    /// Model names this connection is known to have, offered by the pickers
    /// that ask for `connection/model`. Filled when a connection is added
    /// from the list of known services; a decision endpoint has no model
    /// listing to ask, so without this its model name could only be typed
    /// from memory. Nothing is refused for not being here
    #[serde(default)]
    pub models: Vec<String>,
}

/// How long to wait for a whole reply from a provider that does not say.
pub const PROVIDER_TIMEOUT_DEFAULT_SEC: u64 = 180;

/// The two kinds of endpoint a provider can be (see [`ProviderSpec::speaks`])
pub const SPEAKS_CHAT: &str = "chat";
pub const SPEAKS_CHOICE: &str = "choice";

/// The APIs a conversation can be held over (see [`ProviderSpec::api`])
pub const API_CHAT_COMPLETIONS: &str = "chat_completions";
pub const API_MESSAGES: &str = "messages";
pub const API_RESPONSES: &str = "responses";
pub const APIS: [&str; 3] = [API_CHAT_COMPLETIONS, API_MESSAGES, API_RESPONSES];

/// The API a connection's setting names. Absent, or a name this version does
/// not know, is Chat Completions: what every connection spoke before there
/// was a choice
pub fn api_named(api: Option<&str>) -> &'static str {
    let api = api.map(str::trim).unwrap_or_default();
    APIS.iter().copied().find(|a| *a == api).unwrap_or(API_CHAT_COMPLETIONS)
}

/// What a person can agree to send an AI: what a page shows, and a picture
/// of the screen. Each is agreed to per AI (see [`Config::agreed`]), and a
/// kind added here is offered on every AI's row by the settings screen
pub const CONSENT_PAGES: &str = "pages";
pub const CONSENT_PICTURES: &str = "pictures";
pub const CONSENT_KINDS: [&str; 2] = [CONSENT_PAGES, CONSENT_PICTURES];

/// The AI a model name is agreed under: the connection of `jev/jev-latest`
/// is `jev`, and of `@claude/haiku` the installed AI `@claude`. An agreement
/// is with the company at the far end, which is the same whatever model of
/// theirs is named
pub fn consent_row(name: &str) -> String {
    let t = name.trim();
    t.split_once('/').map(|(row, _)| row).unwrap_or(t).trim().to_string()
}

/// Whether sending `kind` to the AI `row` was agreed to
pub fn agreed_to(agreed: &std::collections::BTreeMap<String, Vec<String>>, row: &str, kind: &str) -> bool {
    agreed.get(row.trim()).is_some_and(|kinds| kinds.iter().any(|k| k == kind))
}

/// Whether a page may be handed to the models that would drive it.
///
/// The answer to one question, asked in one place, so that the screen that
/// offers the agreement and the run that relies on it can never differ about
/// what was agreed to
pub enum PageGate {
    /// Agreed, to every model that would be asked
    Ready { models: String },
    /// These models would be asked, and sending pages to `agree` (the AIs
    /// among them not yet agreed to, as [`Config::agreed`] names them) was not
    Consent { models: String, agree: Vec<String> },
    /// Nothing is set to ask
    NoModel,
}

impl PageGate {
    /// Why this is not going ahead, in the words the person reads
    pub fn why(&self) -> String {
        match self {
            PageGate::Ready { .. } => String::new(),
            PageGate::Consent { models, .. } => crate::i18n::tp("msg.words.consent", &[("by", models)]),
            PageGate::NoModel => crate::i18n::t("msg.words.no_model"),
        }
    }

    /// The same, said beside the button that agrees: what goes where, and
    /// what pressing it does. `None` where there is nothing to agree to
    pub fn why_here(&self) -> Option<String> {
        match self {
            PageGate::Consent { models, .. } => Some(crate::i18n::tp("msg.words.consent_here", &[("by", models)])),
            _ => None,
        }
    }

    /// The AIs that agreeing here agrees to, by the names the agreement is
    /// filed under
    pub fn agree(&self) -> &[String] {
        match self {
            PageGate::Consent { agree, .. } => agree,
            _ => &[],
        }
    }
}

/// Which models carry out a goal written in plain words on a page, each as
/// `<connection>/<model>`: the one that picks every move, and the one that
/// writes what is typed. Both see the page.
///
/// Written in two places, the first standing over the second: a browser
/// tab's own, and the app's (the deciding AI under Settings › AI agents,
/// see [`app_words`]). Whatever neither says is the assistant AI's
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct WordsModels {
    /// The one that picks the next move. A decision model is far quicker at
    /// it; left unset, [`Self::words_model`] decides as well
    #[serde(default)]
    pub choose_model: Option<String>,
    /// The one that writes: what to type in a field, and what a page says
    /// when it is asked about. Only a conversation model can
    #[serde(default)]
    pub words_model: Option<String>,
}

impl WordsModels {
    fn named(v: &Option<String>) -> Option<String> {
        v.as_deref().and_then(one_name)
    }

    pub fn choose(&self) -> Option<String> {
        Self::named(&self.choose_model)
    }

    pub fn words(&self) -> Option<String> {
        Self::named(&self.words_model)
    }

    /// These, with each one left unset taken from `under`
    pub fn over(&self, under: &WordsModels) -> WordsModels {
        WordsModels {
            choose_model: self.choose().or_else(|| under.choose()),
            words_model: self.words().or_else(|| under.words()),
        }
    }

    /// These, with each one left unset answered by `assistant` -- the
    /// assistant AI as a model name ("@claude"). What a desk that chose
    /// nothing drives its pages with, the way a folder that chose nothing is
    /// named by it
    pub fn or_assistant(&self, assistant: Option<&str>) -> WordsModels {
        let fill = |v: Option<String>| v.or_else(|| assistant.and_then(one_name));
        WordsModels { choose_model: fill(self.choose()), words_model: fill(self.words()) }
    }

    /// Whether both are chosen: a page is not driven in words before they are
    pub fn complete(&self) -> bool {
        self.choose().is_some() && self.words().is_some()
    }

    /// Both names, once each, in order -- what page contents are handed to
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = [self.choose(), self.words()].into_iter().flatten().collect();
        names.sort();
        names.dedup();
        names
    }
}

/// The app's own models for driving a page in plain words: the deciding AI
/// chosen under Settings › AI agents picks the moves, and nothing is named
/// for the writing, which falls to the assistant AI (see
/// [`WordsModels::or_assistant`])
pub fn app_words(cfg: &Config) -> WordsModels {
    WordsModels { choose_model: cfg.decide_ai.as_deref().and_then(one_name), words_model: None }
}

/// Whether the page `key` of `desk` may be handed to the models that would
/// drive it (see [`Config::agreed`]). Agreed means every AI among them was
/// agreed to
pub fn pages_gate(cfg: Option<&Config>, desk: Option<&Desk>, key: Option<&str>) -> PageGate {
    let Some(cfg) = cfg else {
        return PageGate::NoModel;
    };
    let wanted = desk
        .map(|d| d.words_models(Some(cfg), key))
        .unwrap_or_else(|| app_words(cfg).or_assistant(crate::bridge::assistant_model().as_deref()));
    pages_gate_as(&wanted, &cfg.agreed)
}

/// [`pages_gate`], asked about models already worked out
pub fn pages_gate_as(
    wanted: &WordsModels,
    agreed: &std::collections::BTreeMap<String, Vec<String>>,
) -> PageGate {
    if !wanted.complete() {
        return PageGate::NoModel;
    }
    let names = wanted.names();
    // Said the way the person reads them; agreed to under the AI each is of
    let models = names.iter().map(|n| crate::bridge::shown_name(n)).collect::<Vec<_>>().join(" + ");
    let mut agree: Vec<String> = names
        .iter()
        .map(|n| consent_row(n))
        .filter(|row| !agreed_to(agreed, row, CONSENT_PAGES))
        .collect();
    agree.sort();
    agree.dedup();
    if agree.is_empty() {
        PageGate::Ready { models }
    } else {
        PageGate::Consent { models, agree }
    }
}

/// A provider resolved into what one request needs.
///
/// Carried together because they are decided together and travel together; as
/// a loose tuple, adding the third one meant touching every hand it passed
/// through and the compiler could not say which of the two strings was which.
#[derive(Debug, Clone)]
pub struct ProviderConn {
    pub url: String,
    /// The API a conversation is held over (see [`ProviderSpec::api`])
    pub api: String,
    pub headers: std::collections::HashMap<String, String>,
    /// `None` means wait as long as it takes (the person asked for 0).
    pub timeout: Option<std::time::Duration>,
    /// Which protocol this endpoint answers (see [`ProviderSpec::speaks`])
    pub speaks: String,
    /// The most choices one question to it may list (see
    /// [`ProviderSpec::max_choices`])
    pub max_choices: usize,
    /// The headers whose value came out of the secret store (`@name`), by
    /// name. A key given as `api_key` is not among them: it is the key
    pub secret_headers: Vec<String>,
}

/// The most choices a service that decides takes in one question, when its
/// settings do not say. Jev's, measured 2026-09-24 ("Too many choices. Must
/// have at most 255 choices")
pub const DEFAULT_MAX_CHOICES: usize = 255;

/// The tab bar's width as the window should open it, in pixels.
///
/// One place decides it, because three would disagree: the page is built with
/// it, a drag sends a new one back, and the settings screen writes the same
/// field by hand.
pub const TAB_BAR_DEFAULT_PX: u16 = 290;
/// Narrow enough to be a sliver, wide enough that a tab name is still a name.
/// Below the floor there is only one honest width left, which is none at all
pub const TAB_BAR_MIN_PX: u16 = 150;
pub const TAB_BAR_MAX_PX: u16 = 640;

/// A width as it may actually be used: put away (0), or inside the bounds.
pub fn clamp_tab_bar(px: u16) -> u16 {
    if px == 0 {
        0
    } else {
        px.clamp(TAB_BAR_MIN_PX, TAB_BAR_MAX_PX)
    }
}

pub fn tab_bar_px() -> u16 {
    load()
        .and_then(|c| c.tab_bar_width)
        .map(clamp_tab_bar)
        .unwrap_or(TAB_BAR_DEFAULT_PX)
}

/// The width the right-hand column comes out at when it is asked for.
///
/// Wider than the left bar because what stands in it is a list of changed
/// files and a diff beside it, not a column of names.
pub const SIDE_BAR_DEFAULT_PX: u16 = 380;
/// Below this the diff under the file list is a keyhole rather than a diff.
pub const SIDE_BAR_MIN_PX: u16 = 280;
pub const SIDE_BAR_MAX_PX: u16 = 900;

/// A width as it may actually be used: put away (0), or inside the bounds.
pub fn clamp_side_bar(px: u16) -> u16 {
    if px == 0 {
        0
    } else {
        px.clamp(SIDE_BAR_MIN_PX, SIDE_BAR_MAX_PX)
    }
}

/// How wide the column opens. Nothing written down means nothing shown: the
/// column costs the terminal its width, so it waits to be asked for.
pub fn side_bar_px() -> u16 {
    looked(|c| c.side_bar_width).flatten().map(clamp_side_bar).unwrap_or(0)
}

/// The kinds of tab the column remembers a panel for
pub const SIDE_KINDS: [&str; 3] = ["browser", "ai", "term"];

/// Whether a name can stand for a panel of the column. The page knows which
/// panels there are; this only keeps what is written down to the shape of a
/// name, since it is put into the page as it is
pub fn side_panel_name_ok(name: &str) -> bool {
    !name.is_empty() && name.len() <= 24 && name.bytes().all(|b| b.is_ascii_lowercase())
}

/// The remembered panel of each kind, as the object the page starts from
pub fn side_panels_json() -> String {
    looked(|c| side_panels_of(c.side_panels.as_ref())).unwrap_or_else(|| side_panels_of(None))
}

fn side_panels_of(kept: Option<&std::collections::BTreeMap<String, String>>) -> String {
    let mut out = serde_json::Map::new();
    for (kind, panel) in kept.into_iter().flatten() {
        if SIDE_KINDS.contains(&kind.as_str()) && side_panel_name_ok(panel) {
            out.insert(kind.clone(), serde_json::Value::String(panel.clone()));
        }
    }
    serde_json::Value::Object(out).to_string()
}

/// Default order of the auxiliary key row. Backspace first (see `cast_keys`), then the
/// frequently used Esc/Tab, the arrows, Space and Enter; F1-F12 and Ctrl/Alt come later
/// (reachable by scrolling sideways). Users can freely override this via cast_keys in config
pub fn cast_keys_default() -> Vec<String> {
    [
        "backspace", "esc", "tab", "left", "up", "down", "right", "space", "enter", "ctrl", "alt",
        "home", "end", "pageup", "pagedown", "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9",
        "f10", "f11", "f12",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// Get the auxiliary key row from config (default if unset). Passed to the relay screen client
///
/// Backspace always leads it, whatever order was written. It is the phone's only
/// Backspace besides its own keyboard: the input row once had a ⌫ of its own, and on a
/// screen 390 pixels wide that button was room taken from the field
pub fn cast_keys() -> Vec<String> {
    let keys = load()
        .and_then(|c| c.cast_keys)
        .filter(|v| !v.is_empty())
        .unwrap_or_else(cast_keys_default);
    backspace_first(keys)
}

fn backspace_first(keys: Vec<String>) -> Vec<String> {
    let mut out = vec!["backspace".to_string()];
    out.extend(keys.into_iter().filter(|k| !k.eq_ignore_ascii_case("backspace")));
    out
}

/// Decide where WebView2 stores its data, based on config. To avoid Drive cache churn
/// and EBWebView sync notifications, the default is the non-synced local folder (%LOCALAPPDATA%)
/// What the browser should call itself, if anything was asked for.
///
/// Read once when the browser window opens: a name that changed under a page
/// mid-visit would be a different browser halfway through a login
pub fn user_agent() -> Option<String> {
    load()
        .and_then(|c| c.user_agent)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Where the window's own browser keeps its data: WebView2's on Windows, the
/// Chromium inside the app on a Mac -- each under a name that says which
pub fn browser_data_dir() -> std::path::PathBuf {
    browser_store(if cfg!(target_os = "macos") { "window-chromium" } else { "webview2" })
}

/// Where the browser on this machine keeps its profiles.
///
/// Beside the window's store rather than inside it: these are two different
/// browsers and their stores are different things, and one folder holding both
/// is a folder neither can be told to clear.
pub fn chromium_data_dir() -> std::path::PathBuf {
    browser_store("chromium")
}

fn browser_store(leaf: &str) -> std::path::PathBuf {
    let mode = load()
        .and_then(|c| c.browser_data)
        .unwrap_or_default();
    match mode.trim() {
        "portable" => install_path(leaf),
        "" | "local" => local_appdata().join("ShikishaTerm").join(leaf),
        // A folder the person named. The window's store went straight into it,
        // so that is where it stays, and anything else goes beside it
        other if leaf == "webview2" => std::path::PathBuf::from(other),
        other => std::path::PathBuf::from(other).join(leaf),
    }
}

fn local_appdata() -> std::path::PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| root_dir().join("data"))
}

/// This machine's own folder for the app, never copied anywhere: what must
/// not travel with the program's folder -- which a cloud drive may be
/// copying to other machines -- goes here
pub fn machine_dir() -> std::path::PathBuf {
    local_appdata().join("ShikishaTerm")
}

/// Remote UI settings. Off by default since this lets AI be operated from afar
#[derive(Debug, Clone, Deserialize)]
pub struct RemoteSpec {
    #[serde(default)]
    pub enabled: bool,
    /// "auto" (tries Tailscale, then LAN) / "127.0.0.1" / an explicit IP
    #[serde(default = "default_bind")]
    pub bind: String,
    #[serde(default = "default_remote_port")]
    pub port: u16,
    /// Explicitly allow exposing this outside the private network
    #[serde(default)]
    pub allow_public: bool,
    /// Optional second factor on top of the URL token. Empty = off (the
    /// token alone opens the board — the user's own risk to accept). Set,
    /// the phone must enter it once per app run; notification URLs then
    /// carry only the token, never this
    #[serde(default)]
    pub password: String,
    /// Keep the pairing on the phone: the token stays in the URL (bookmarkable)
    /// and in persistent storage, so a discarded tab or a closed browser does
    /// not cost a QR scan. The "disconnect" control still ends every session at
    /// once — the phone's screen goes dark and its touches reach nothing — but
    /// the token is unchanged, so that phone can pair again by opening the link;
    /// shutting it out for good means changing this string. Off (default) = the
    /// token lives only in the tab's session storage and every disconnect
    /// rotates it as well
    #[serde(default)]
    pub sticky_token: bool,
    /// The token itself when sticky: written by the person (or generated
    /// into the settings field for them). Plain text in config.json — the
    /// trade they accepted. Used only when `sticky_token` is on and it is at
    /// least 16 characters; otherwise the usual persisted random token
    #[serde(default)]
    pub fixed_token: String,
}

impl Default for RemoteSpec {
    fn default() -> Self {
        Self {
            enabled: false,
            bind: default_bind(),
            port: default_remote_port(),
            allow_public: false,
            password: String::new(),
            sticky_token: false,
            fixed_token: String::new(),
        }
    }
}

/// Bounds for a pasted/attached file. Nothing here executes the file (it is saved
/// beside the tab and only its path is handed to the AI), so `extensions` is a UX
/// guard and a nudge to be deliberate — power users can widen it at their own risk.
#[derive(Debug, Clone, Deserialize)]
pub struct AttachSpec {
    /// Max size of one attachment, in megabytes.
    #[serde(default = "default_attach_mb")]
    pub max_mb: u32,
    /// Extensions the user opted into (lowercase, no dot).
    #[serde(default = "default_attach_ext")]
    pub extensions: Vec<String>,
}

impl Default for AttachSpec {
    fn default() -> Self {
        Self {
            max_mb: default_attach_mb(),
            extensions: default_attach_ext(),
        }
    }
}

fn default_attach_mb() -> u32 {
    25
}

/// A one-click action in the sub-input bar. `body` is text to insert into the
/// composer (the beginner default) or, when `lua` is true, Lua run in the scoped
/// sandbox (advanced). Advanced is per-action, so a list can mix both freely.
///
/// Or a folder of them (`kind: "folder"`): a button that, pressed, shows what
/// is inside it in the bar, with the way back first -- the same shape the quick
/// commands' folders have, as deep as anyone cares to nest them.
#[derive(Debug, Clone, Deserialize)]
pub struct ActionSpec {
    /// Button label shown in the bar.
    pub label: String,
    /// Text to insert, or Lua source when `lua` is set.
    #[serde(default)]
    pub body: String,
    /// Advanced: `body` is Lua run in the sandbox, not text to insert.
    #[serde(default)]
    pub lua: bool,
    /// `"folder"` for a folder; nothing for an action
    #[serde(default)]
    pub kind: Option<String>,
    /// What a folder holds, in the bar's order
    #[serde(default)]
    pub items: Vec<ActionSpec>,
}

impl ActionSpec {
    pub fn is_folder(&self) -> bool {
        self.kind.as_deref() == Some(ACTION_FOLDER)
    }
}

/// The `kind` an action is written with when it is a folder
pub const ACTION_FOLDER: &str = "folder";

/// The action standing at `path`: the places walked down from the top, the
/// folders' places first. Nothing when the path leaves the list or walks into
/// an action that is not a folder
pub fn action_at<'a>(list: &'a [ActionSpec], path: &[usize]) -> Option<&'a ActionSpec> {
    let (first, rest) = path.split_first()?;
    let a = list.get(*first)?;
    if rest.is_empty() {
        return Some(a);
    }
    if !a.is_folder() {
        return None;
    }
    action_at(&a.items, rest)
}

/// The quick actions for the sub-input bar (empty if none configured).
pub fn actions() -> Vec<ActionSpec> {
    looked(|c| c.actions.clone()).unwrap_or_default()
}

/// Bounds and stall behavior for work one tab hands to another: the rounds an
/// AI may ask another tab (`ask_tab`), and a page's 🗣 run (moves, time,
/// output, settling, the brake). The limits are a runaway safety net;
/// `on_limit` decides what happens when one is reached. Every limit accepts 0
/// to mean "no limit".
#[derive(Debug, Clone, Deserialize)]
pub struct OperateSpec {
    /// Operator turns before the safety net trips. 0 = unlimited.
    #[serde(default = "default_operate_rounds")]
    pub max_rounds: u32,
    /// Wall-clock seconds before the safety net trips. 0 = unlimited.
    #[serde(default = "default_operate_seconds")]
    pub max_seconds: u32,
    /// Operator output characters (a rough token proxy) before the net trips. 0 = unlimited.
    #[serde(default = "default_operate_tokens")]
    pub max_tokens: u32,
    /// What to do when a limit is reached:
    ///   "stop"     ... halt and tell the operator (default; the safe textbook choice)
    ///   "continue" ... reset the budget and keep going, trusting the operator to
    ///                  judge DONE itself (never stop on the user mid-task)
    #[serde(default = "default_operate_on_limit")]
    pub on_limit: String,
    /// After each browser action, how long to wait for the page to settle (its
    /// text to stop changing) before reading it back, in milliseconds. Guards
    /// against reading a half-rendered page. 0 disables the wait.
    #[serde(default = "default_operate_settle_ms")]
    pub settle_ms: u32,
    /// A brake before the operator acts, so a person can hold a risky step:
    ///   "off"   ... run every action immediately (default)
    ///   "sends" ... pause for approval only before a submit/click/auth step
    ///   "all"   ... pause for approval before every action
    /// Approval is a button shown on the target page; declining holds the run.
    #[serde(default = "default_operate_confirm")]
    pub confirm: String,
    /// How deep work handed between AI tabs may nest: 1 lets a lead hand work
    /// to workers and no further, 2 lets those workers hand some on, and so
    /// on. Never unlimited -- anything under 1 is read as 1 (see `depth`)
    #[serde(default = "default_operate_depth")]
    pub max_depth: u32,
}

impl OperateSpec {
    /// The nesting allowed, whatever the file says: a value that cannot be a
    /// depth is the smallest one, never "no limit"
    pub fn depth(&self) -> u32 {
        self.max_depth.max(1)
    }
}

impl Default for OperateSpec {
    fn default() -> Self {
        Self {
            max_rounds: default_operate_rounds(),
            max_seconds: default_operate_seconds(),
            max_tokens: default_operate_tokens(),
            on_limit: default_operate_on_limit(),
            settle_ms: default_operate_settle_ms(),
            confirm: default_operate_confirm(),
            max_depth: default_operate_depth(),
        }
    }
}

fn default_operate_depth() -> u32 {
    1
}

fn default_operate_rounds() -> u32 {
    40
}
fn default_operate_seconds() -> u32 {
    900
}
fn default_operate_tokens() -> u32 {
    400_000
}
fn default_operate_on_limit() -> String {
    "stop".into()
}
fn default_operate_settle_ms() -> u32 {
    1800
}
fn default_operate_confirm() -> String {
    "off".into()
}

/// The operate limits/policy (defaults if none configured).
pub fn operate() -> OperateSpec {
    looked(|c| c.operate.clone()).unwrap_or_default()
}

/// How AIs conferring is shown and kept short.
#[derive(Debug, Clone, Deserialize)]
pub struct ConferSpec {
    /// Open the conversation panel on the conference when one tab asks
    /// another. On unless turned off: the person asked to see it happen
    #[serde(default = "yes")]
    pub open: bool,
    /// How the conversations of AIs are told apart: "cli" -- by the CLI
    /// conversation of the tab that began each; "judge" -- the same, and the
    /// deciding AI asked whether one an AI begins on its own belongs to one
    /// the desk already has. Absent: "judge" when a deciding AI is chosen,
    /// "cli" otherwise (the settings show which, as a value)
    #[serde(default)]
    pub merge: Option<String>,
    /// The most characters a line may have. 0 = no limit. A number too large
    /// to be one is read as the largest there is, rather than taking every
    /// other setting in the file down with it
    #[serde(default = "default_line_max", deserialize_with = "saturating_u32")]
    pub line_max: u32,
}

impl Default for ConferSpec {
    fn default() -> Self {
        Self { open: true, merge: None, line_max: default_line_max() }
    }
}

/// Whether the deciding AI is asked where a conversation of AIs belongs (see
/// [`ConferSpec::merge`])
pub fn confer_merges(cfg: &Config) -> bool {
    match cfg.confer.merge.as_deref() {
        Some("judge") => true,
        Some(_) => false,
        None => cfg.decide_ai.as_deref().is_some_and(|m| !m.trim().is_empty()),
    }
}

/// A count as written, held to what a `u32` holds: a negative one is 0, a
/// larger one is the largest, and one that is not a number is refused
fn blank_is_none<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(Option::<String>::deserialize(d)?.filter(|s| !s.trim().is_empty()))
}

fn saturating_u32<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    match v.as_f64() {
        Some(n) if n.is_finite() => Ok(n.clamp(0.0, u32::MAX as f64) as u32),
        _ => Err(serde::de::Error::custom(format!("{v} is not a count"))),
    }
}

fn default_line_max() -> u32 {
    crate::convo::confer::LINE_MAX
}

pub fn confer() -> ConferSpec {
    looked(|c| c.confer.clone()).unwrap_or_default()
}

fn default_attach_ext() -> Vec<String> {
    ["jpg", "jpeg", "png", "gif", "webp", "pdf"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

fn default_bind() -> String {
    "auto".into()
}
fn default_remote_port() -> u16 {
    8787
}

/// What a secret may be used for.
///
/// The value is only half of a credential; the other half is what it is for,
/// and that half is not a secret. Kept beside the value rather than in
/// `config.json` so that a settings file shared with somebody cannot quietly
/// widen what a password on this machine is allowed to do.
#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub struct SecretMeta {
    /// Whether a script a person set going may use this.
    ///
    /// On by default, because that is what registering a password is normally
    /// for. Off is meaningful too: a key that only an AI's errands ever touch
    /// is one a person cannot spend by hand, and the two questions are asked
    /// separately for that reason
    #[serde(default = "yes")]
    pub human: bool,
    /// Whether a script that an AI's turn set going may use this.
    ///
    /// Off by default, and separately from the permission table: that table
    /// says whether an AI may *fill in a password at all*, and this says
    /// *which* ones -- "let it sign in to the forum" without also meaning
    /// "let it sign in to the thing that can delete the DNS records"
    #[serde(default)]
    pub ai: bool,
    /// The addresses this may be typed into. Empty means nowhere: a stored
    /// password is not something to hand to whatever page happens to be open.
    ///
    /// Each one is a whole address, written out: `https://example.com`,
    /// `https://example.com/api`, `https://*.example.com`. What is written is
    /// what is compared -- there is no shorthand to learn and no rule that
    /// turns one thing into another behind the person's back. See
    /// [`url_fault`] for what a line may say and [`Self::may_fill`] for how
    /// far each part reaches
    #[serde(default)]
    pub urls: Vec<String>,
    /// One line saying what this is, for the person reading the list later
    #[serde(default)]
    pub desc: String,
}

fn yes() -> bool {
    true
}

/// One address, in the four parts that decide whether a password goes in.
///
/// Both sides of the comparison are read into this, so the page and the line
/// somebody typed are held to the same reading of what an address is.
#[derive(Debug)]
pub struct Place {
    scheme: String,
    /// Lower case. `*.example.com` on an entry means the site and everything
    /// under it; a page never carries a star
    host: String,
    port: u16,
    /// Always begins with `/`. `/` means the whole site
    path: String,
}

/// The suffixes everybody shares. `*.` in front of one of these is not a site,
/// it is the whole internet with a shape, and a password would be handed to
/// whoever registers next. Not the public suffix list -- the common ones, and
/// the shape of the rest is caught by asking for two labels
const SHARED_SUFFIX: &[&str] = &[
    "com", "net", "org", "jp", "io", "dev", "app", "co", "ne", "or", "co.jp", "ne.jp", "or.jp",
    "co.uk", "com.au", "com.br", "co.kr", "com.cn",
];

const URL_SCHEMES: &[&str] = &["http", "https"];

pub(crate) fn secret_url_policy_json() -> String {
    serde_json::json!({"schemes": URL_SCHEMES, "suffixes": SHARED_SUFFIX, "maxPort": u16::MAX}).to_string()
}

fn default_port(scheme: &str) -> u16 {
    if scheme == "http" {
        80
    } else {
        443
    }
}

impl Place {
    /// Split an address into its parts. Nothing is guessed: an address with no
    /// scheme is not an address
    fn split(text: &str) -> Option<Self> {
        let t = text.trim();
        let (scheme, rest) = t.split_once("://")?;
        let scheme = scheme.to_ascii_lowercase();
        if !URL_SCHEMES.contains(&scheme.as_str()) {
            return None;
        }
        // Anything after ? or # is not part of where the page is
        let rest = rest.split(['?', '#']).next().unwrap_or("");
        let (hostport, path) = match rest.find('/') {
            Some(at) => (&rest[..at], rest[at..].to_string()),
            None => (rest, "/".to_string()),
        };
        if hostport.is_empty() || hostport.contains('@') || hostport.contains('[') {
            return None; // credentials in an address, and IPv6, are not read here
        }
        let (host, port) = match hostport.rsplit_once(':') {
            Some((h, p)) => (h, p.parse::<u16>().ok()?),
            None => (hostport, default_port(&scheme)),
        };
        if host.is_empty() {
            return None;
        }
        Some(Place {
            host: host.to_ascii_lowercase(),
            port,
            path,
            scheme,
        })
    }

    /// The page in front of the person
    fn page(url: &str) -> Option<Self> {
        let me = Self::split(url)?;
        if me.host.contains('*') {
            return None; // a page cannot be a pattern
        }
        Some(me)
    }

    /// A line somebody wrote in the settings
    fn entry(text: &str) -> Option<Self> {
        if url_fault(text).is_some() {
            return None;
        }
        Self::split(text)
    }

    /// Whether this entry is the whole site: no path, `/`, or `/*`. The
    /// same reading of its path as [`Self::covers`] makes
    fn whole(&self) -> bool {
        let want = self.path.trim_end_matches('*');
        want.strip_suffix('/').unwrap_or(want).is_empty()
    }

    /// Whether this entry reaches that page
    fn covers(&self, page: &Self) -> bool {
        if self.scheme != page.scheme || self.port != page.port {
            return false;
        }
        let host_ok = match self.host.strip_prefix("*.") {
            // The site itself as well as what is under it: writing
            // `*.example.com` and then not being let into example.com is the
            // kind of surprise that gets worked around with a second entry
            Some(under) => page.host == under || page.host.ends_with(&format!(".{under}")),
            None => page.host == self.host,
        };
        if !host_ok {
            return false;
        }
        let want = self.path.trim_end_matches('*');
        let want = want.strip_suffix('/').unwrap_or(want);
        // "" (the whole site) covers everything; otherwise the page's path has
        // to be that path, or something inside it
        want.is_empty()
            || page.path == want
            || page.path.starts_with(&format!("{want}/"))
    }
}

/// The secrets in the file that nothing in the settings claims any more.
///
/// A secret belongs to the thing that uses it and is let go of with it, so
/// this should be empty. It will not always be: a settings file edited by
/// hand, a desk deleted in an older version, a name changed underneath.
/// Rather than keep a screen for tidying, the settings say when there is
/// something to tidy.
///
/// Only the shapes this program files things under are judged. Anything else
/// -- a name a person invented, a key an older version wrote -- is left alone,
/// because "I do not recognise it" is not the same as "nobody wants it".
pub fn orphan_secrets(cfg: &Config, keys: &[String]) -> Vec<String> {
    let (spaces, _) = cfg.resolve_desks();
    // A destination keeps its token as "@name". Two fields carry one, and
    // the rest of the destinations have nothing to keep. Every desk's, since
    // each keeps its own
    let refs: std::collections::HashSet<String> = spaces
        .iter()
        .flat_map(|s| s.notify.values())
        .flat_map(|d| match d {
            crate::notify::Destination::Slack { webhook }
            | crate::notify::Destination::Discord { webhook } => vec![webhook.clone()],
            crate::notify::Destination::Telegram { token, .. } => vec![token.clone()],
            _ => Vec::new(),
        })
        .filter_map(|r| r.strip_prefix('@').map(str::to_string))
        .collect();
    keys.iter()
        .filter(|k| {
            let k = k.as_str();
            // provider/<name>. One with a desk's name in it as well, from
            // before the connections were the app's, is nobody's now
            if let Some(rest) = k.strip_prefix("provider/") {
                return rest.contains('/') || !cfg.providers.contains_key(rest);
            }
            if k.starts_with("notify/") {
                return !refs.contains(k);
            }
            if let Some(name) = k.strip_prefix("git/") {
                // git/<account>: the app's, the same on every desk
                return !cfg.git_accounts.iter().any(|a| a.name == name);
            }
            if let Some(rest) = k.strip_prefix("ssh/") {
                // ssh/<desk>/<tab>/<what>
                let mut part = rest.split('/');
                let (Some(desk), Some(tab)) = (part.next(), part.next()) else {
                    return false;
                };
                return !spaces.iter().any(|s| {
                    s.id == desk
                        && s.tabs
                            .iter()
                            .any(|t| t.cfg.id.as_deref().unwrap_or_default() == tab)
                });
            }
            if k.contains('/') {
                return false; // a shape this version does not know
            }
            match k.split_once('.') {
                // <desk>.<name>, the ones automation asks for
                Some((desk, _)) => !spaces.iter().any(|s| s.id == desk),
                None => false,
            }
        })
        .cloned()
        .collect()
}

/// Why this line cannot be used, as the key of the sentence to show, or None.
///
/// The screen asks this while somebody types and the store asks it before
/// saving, so a line that is refused is refused for a reason that was already
/// on the screen.
pub fn url_fault(text: &str) -> Option<&'static str> {
    let t = text.trim();
    if t.is_empty() {
        return Some("err.secret_url.empty");
    }
    if t.chars().any(char::is_whitespace) {
        return Some("err.secret_url.unreadable");
    }
    let Some((scheme, rest)) = t.split_once("://") else {
        return Some("err.secret_url.scheme");
    };
    if !URL_SCHEMES.contains(&scheme.to_ascii_lowercase().as_str()) {
        return Some("err.secret_url.scheme");
    }
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if host.is_empty() || host.contains('@') {
        return Some("err.secret_url.unreadable");
    }
    let stars = host.matches('*').count();
    if stars > 0 {
        // One star, at the front, followed by a dot. In the middle it either
        // means nothing or matches a name somebody else owns
        if stars > 1 || !host.starts_with("*.") {
            return Some("err.secret_url.star_place");
        }
        let under = host[2..].split(':').next().unwrap_or("");
        if under.split('.').count() < 2 || SHARED_SUFFIX.contains(&under) {
            return Some("err.secret_url.star_wide");
        }
    }
    if Place::split(t).is_none() {
        return Some("err.secret_url.unreadable");
    }
    None
}

impl Default for SecretMeta {
    fn default() -> Self {
        Self {
            human: true,
            ai: false,
            urls: Vec::new(),
            desc: String::new(),
        }
    }
}

impl SecretMeta {
    /// Whether this side of the machine may use it at all.
    ///
    /// The two answers are independent: a secret may be for people, for an
    /// AI's errands, for both, or -- while somebody is in the middle of
    /// setting one up -- for neither, which simply means nothing can use it
    pub fn may_use(&self, who: crate::grants::Subject) -> bool {
        match who {
            crate::grants::Subject::Ai => self.ai,
            crate::grants::Subject::Human => self.human,
        }
    }

    /// Whether a page at this address is one this secret may be typed into.
    ///
    /// Compared part by part after parsing, never by how the address starts:
    /// `https://github.com.evil.example/` begins with the right letters and is
    /// somebody else entirely.
    ///
    /// - the scheme has to match, so a page dropped to `http` is not the
    ///   `https` page that was allowed
    /// - the host has to match, or fall under a `*.` written at the front
    /// - a port written down has to match; left out, it is the scheme's own
    /// - a path written down is a prefix, and it ends at a `/`: `/api` covers
    ///   `/api` and `/api/keys`, and not `/apiary`. Nothing (or `/*`) covers
    ///   the whole site
    /// - what comes after `?` is never part of the decision
    pub fn may_fill(&self, url: &str) -> bool {
        site_allows(&self.urls, url)
    }
}

/// Whether `url` is one of the places `sites` name, by the rules of
/// [`SecretMeta::may_fill`]. The one test for "may a secret go here", for a
/// field being typed into and for a password challenge being answered alike
pub fn site_allows(sites: &[String], url: &str) -> bool {
    let Some(page) = Place::page(url) else {
        return false;
    };
    sites.iter().filter_map(|u| Place::entry(u)).any(|e| e.covers(&page))
}

/// The entries of `sites` that name a whole site: no path, or `/`
pub fn whole_sites(sites: &[String]) -> Vec<String> {
    sites.iter().filter(|u| Place::entry(u).is_some_and(|e| e.whole())).cloned().collect()
}

/// Whether a password challenge (CDP's `Fetch.authRequired`) is one the
/// armed credentials may answer: the server of the request itself asked (not
/// a proxy on the way), and the request is to an allowed site
pub fn challenge_allowed(sites: &[String], params: &serde_json::Value) -> bool {
    let from_server = params.pointer("/authChallenge/source").and_then(|s| s.as_str()).is_none_or(|s| s == "Server");
    let url = params.pointer("/request/url").and_then(|u| u.as_str()).unwrap_or_default();
    from_server && site_allows(sites, url)
}

/// secrets.json: a file holding only credentials, kept separate (never share)
#[derive(Debug, Deserialize, Default)]
pub struct Secrets {
    /// Auth info used by the HTTP gateway (not readable from scripts)
    #[serde(default)]
    pub tokens: std::collections::HashMap<String, String>,
    /// Description of each token (shown in the GUI list; the value itself never is)
    #[serde(default)]
    pub descriptions: std::collections::HashMap<String, String>,
    /// What each secret is allowed to be used for, beside its value. Absent
    /// means the careful answer: not for AI, and no site to be typed into
    #[serde(default)]
    pub meta: std::collections::HashMap<String, SecretMeta>,
    /// Remote UI token. Setting this pins the URL and avoids needing to re-pair
    #[serde(default)]
    pub remote_token: Option<String>,
}

impl Config {
    /// What is wrong with the secrets file, if it cannot be read. The readers
    /// below treat a file they cannot open as empty, which is right for them
    /// and silent for the person -- this is the part that says so
    pub fn secrets_problem(&self, password: Option<&str>) -> Option<String> {
        let path = self.secrets_path().filter(|p| p.exists())?;
        crate::crypto::read_maybe_encrypted(&path, password)
            .and_then(|t| {
                serde_json::from_str::<Secrets>(&t)
                    .with_context(|| crate::i18n::t("err.config.secrets_json_invalid"))
            })
            .err()
            .map(|e| format!("secrets: {e:#}"))
    }

    /// Path to the secrets file. A relative path is resolved next to config.json.
    ///
    /// Without an explicit setting, this defaults to config/secrets.json. Otherwise
    /// the app would be unable to read secrets the settings GUI created in the
    /// default location (registered, but unusable). The reader treats a missing
    /// file as empty
    pub fn secrets_path(&self) -> Option<std::path::PathBuf> {
        let p = self.secrets.as_deref().unwrap_or("secrets.json");
        if std::path::Path::new(p).is_absolute() {
            return Some(std::path::PathBuf::from(p));
        }
        let mut c = config_file_path();
        c.set_file_name(p);
        Some(c)
    }

    /// Remote UI token (used if present in secrets)
    pub fn remote_token(&self, password: Option<&str>) -> Option<String> {
        let path = self.secrets_path()?;
        crate::crypto::read_maybe_encrypted(&path, password)
            .ok()
            .and_then(|t| serde_json::from_str::<Secrets>(&t).ok())
            .and_then(|s| s.remote_token)
            .filter(|t| t.len() >= 16)
    }

    /// Retrieve the auth info used by the HTTP gateway (never passed to scripts)
    pub fn resolve_tokens(
        &self,
        password: Option<&str>,
    ) -> std::collections::HashMap<String, String> {
        let Some(path) = self.secrets_path() else {
            return Default::default();
        };
        crate::crypto::read_maybe_encrypted(&path, password)
            .ok()
            .and_then(|t| serde_json::from_str::<Secrets>(&t).ok())
            .map(|s| s.tokens)
            .unwrap_or_default()
    }

    /// What every stored secret is for, by its full name. Read beside the
    /// values, from the same file and the same password, so the two cannot
    /// disagree about which secret is which
    pub fn resolve_secret_terms(
        &self,
        password: Option<&str>,
    ) -> std::collections::HashMap<String, SecretMeta> {
        let Some(path) = self.secrets_path() else {
            return Default::default();
        };
        list_secrets(&path, password)
            .map(|list| list.into_iter().collect())
            .unwrap_or_default()
    }
}

// -- Secrets store (equivalent to GitHub Secrets) ---------------------------
// Referenced by key name; the value itself is never returned. Writing encrypts
// it if a password is set. Reads/writes the whole JSON so other entries such
// as notify and remote_token aren't clobbered

/// Read the secrets file as JSON (empty if missing)
fn read_secrets_value(
    path: &std::path::Path,
    password: Option<&str>,
) -> anyhow::Result<serde_json::Value> {
    if !path.exists() {
        return Ok(serde_json::json!({}));
    }
    let text = crate::crypto::read_maybe_encrypted(path, password)?;
    Ok(serde_json::from_str(&text).unwrap_or_else(|_| serde_json::json!({})))
}

/// Write the secrets file back (encrypted if a password is set)
fn write_secrets_value(
    path: &std::path::Path,
    password: Option<&str>,
    root: &serde_json::Value,
) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_string_pretty(root)?;
    match password {
        Some(pw) if !pw.is_empty() => {
            let env = crate::crypto::encrypt(&json, pw)?;
            crate::crypto::write_atomic(path, &serde_json::to_string_pretty(&env)?)
        }
        _ => crate::crypto::write_atomic(path, &json),
    }
}

/// Whether the store may hold something under this name.
///
/// Two shapes live in one flat store, and the punctuation is what tells them
/// apart. `.` separates a desk from the name a person typed
/// (`blog.github`); `/` marks the names the program makes for itself
/// (`ssh/blog/prod/password`, `provider/deepseek`), which no script can ask
/// for. Everything else is refused, so a name cannot be made to mean a
/// different one
pub fn valid_secret_key(key: &str) -> bool {
    !key.is_empty()
        && !key.contains("..")
        && !key.starts_with(['.', '/'])
        && !key.ends_with(['.', '/'])
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/'))
}

/// Whether a person may type this as the name of a secret.
///
/// One word: no `.` and no `/`. Those two are how the store tells a
/// desk's secrets from the program's own, so a name carrying either
/// could be made to read as something it is not
pub fn valid_secret_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

/// The name a desk's secret is stored under: what the person typed, with
/// the desk it belongs to in front. One place decides this, because the
/// screen that writes it and the script that asks for it must agree
pub fn desk_secret_key(desk_id: &str, name: &str) -> String {
    format!("{desk_id}.{name}")
}

/// One secret's value, for the program itself.
///
/// The program's own door, the same one [`crate::caps::Capabilities::secret_value`]
/// opens -- used where there is no running app to ask, such as the settings
/// server working out whether this desk's GitHub token still works. A
/// script never arrives here, and nothing that answers a page returns what this
/// hands back
pub fn secret_value(
    path: &std::path::Path,
    password: Option<&str>,
    key: &str,
) -> Option<String> {
    read_secrets_value(path, password)
        .ok()?
        .get("tokens")?
        .get(key)?
        .as_str()
        .map(str::to_string)
        .filter(|v| !v.trim().is_empty())
}

/// List of secrets (names and what they are for). **Values are never returned**
pub fn list_secrets(
    path: &std::path::Path,
    password: Option<&str>,
) -> anyhow::Result<Vec<(String, SecretMeta)>> {
    let root = read_secrets_value(path, password)?;
    let metas = root.get("meta").and_then(|v| v.as_object());
    let descs = root.get("descriptions").and_then(|v| v.as_object());
    let mut out: Vec<(String, SecretMeta)> = root
        .get("tokens")
        .and_then(|v| v.as_object())
        .map(|t| {
            t.keys()
                .map(|k| {
                    let mut m: SecretMeta = metas
                        .and_then(|m| m.get(k))
                        .and_then(|v| serde_json::from_value(v.clone()).ok())
                        .unwrap_or_default();
                    // A file written before secrets had anything but a line of
                    // description still has that line, and it is still the
                    // answer to "what is this"
                    if m.desc.is_empty() {
                        m.desc = descs
                            .and_then(|d| d.get(k))
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                    }
                    (k.clone(), m)
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

/// Add or change a secret (write-only; once saved, the value can't be read back).
///
/// `value` empty leaves whatever is stored alone, so what a secret is *for*
/// can be changed without typing the password again -- the screen has no way
/// to show it, so asking for it to toggle a checkbox would mean going to find
/// it a second time
/// Where each secret filed under a desk or a tab whose id changed goes: what
/// a desk's or a tab's secrets are filed under holds its id
/// (`desk_secret_key`, `ssh/<desk>/<tab>/`), and left where they were they
/// would belong to nobody, and to whichever desk or tab was given the old id
/// next.
///
/// `moves` are (from, to) places ([`secrets_movable`]) named by the ids as
/// they were, and they apply all at once: two desks that swapped ids swap
/// their secrets, where moving one place after the other would file the first
/// desk's over the second's and then carry both back. A key under two places
/// (a desk's connections, and one tab's among them) goes by the narrower.
/// Worked out from the store as it is and written by nobody: an error, naming
/// the key, when a secret would land on a name another one keeps -- refused
/// before anything is written, since writing it would lose one of the two.
/// The renames, as (old key, new key)
pub fn plan_secret_moves(
    path: &std::path::Path,
    password: Option<&str>,
    moves: &[(String, String)],
) -> anyhow::Result<Vec<(String, String)>> {
    // Locked (a master password is set and not given), the store cannot be
    // read, and what is in it cannot be moved
    let root = read_secrets_value(path, password)
        .map_err(|e| anyhow::anyhow!(crate::i18n::tp("err.secret.move_locked", &[("error", &format!("{e:#}"))])))?;
    let mut keys: Vec<String> = Vec::new();
    for side in ["tokens", "meta", "descriptions"] {
        for k in root.get(side).and_then(|v| v.as_object()).into_iter().flat_map(|o| o.keys()) {
            if !keys.contains(k) {
                keys.push(k.clone());
            }
        }
    }
    let mut plan = Vec::new();
    for key in &keys {
        let Some((from, to)) = moves.iter().filter(|(from, _)| key.starts_with(from.as_str())).max_by_key(|(from, _)| from.len())
        else {
            continue;
        };
        let new = format!("{to}{}", &key[from.len()..]);
        if new == *key {
            continue;
        }
        if !valid_secret_key(&new) {
            anyhow::bail!(crate::i18n::t("err.config.invalid_key_chars"));
        }
        plan.push((key.clone(), new));
    }
    let moved: std::collections::HashSet<&str> = plan.iter().map(|(old, _)| old.as_str()).collect();
    let mut taken: std::collections::HashSet<&str> = keys.iter().map(String::as_str).filter(|k| !moved.contains(k)).collect();
    for (_, new) in &plan {
        if !taken.insert(new.as_str()) {
            anyhow::bail!(crate::i18n::tp("err.secret.move_taken", &[("key", new)]));
        }
    }
    Ok(plan)
}

/// The renames [`plan_secret_moves`] worked out, made in one write: every
/// secret's value, what it is for and its line of description go to the new
/// name together. Nothing is written when there is nothing to rename
pub fn rename_secrets(path: &std::path::Path, password: Option<&str>, plan: &[(String, String)]) -> anyhow::Result<()> {
    if plan.is_empty() {
        return Ok(());
    }
    let to: std::collections::HashMap<&str, &str> = plan.iter().map(|(old, new)| (old.as_str(), new.as_str())).collect();
    let mut root = read_secrets_value(path, password)?;
    for side in ["tokens", "meta", "descriptions"] {
        if let Some(o) = root.get_mut(side).and_then(|v| v.as_object_mut()) {
            *o = std::mem::take(o)
                .into_iter()
                .map(|(k, v)| (to.get(k.as_str()).map_or(k, |n| n.to_string()), v))
                .collect();
        }
    }
    write_secrets_value(path, password, &root)
}

/// Whether `from` and `to` are the same kind of place secrets are filed
/// under by an id, and nothing else: a desk's (`<desk>.`), a desk's
/// destinations (`notify/<desk>/`), a desk's connections (`ssh/<desk>/`) or a
/// tab's (`ssh/<desk>/<tab>/`). What [`plan_secret_moves`] may be asked to move
pub fn secrets_movable(from: &str, to: &str) -> bool {
    let kind = |p: &str| -> Option<(&'static str, usize)> {
        let part = |s: &str| !s.is_empty() && !s.contains(['/', '.']);
        if let Some(id) = p.strip_suffix('.').filter(|id| part(id)) {
            return Some(("desk", id.len()));
        }
        let parts: Vec<&str> = p.strip_suffix('/')?.split('/').collect();
        match parts.as_slice() {
            ["notify", d] if part(d) => Some(("notify", 1)),
            ["ssh", d] if part(d) => Some(("ssh", 1)),
            ["ssh", d, t] if part(d) && part(t) => Some(("ssh", 2)),
            _ => None,
        }
    };
    match (kind(from), kind(to)) {
        (Some((a, n)), Some((b, m))) if a == b && from != to => a == "desk" || n == m,
        _ => false,
    }
}

pub fn upsert_secret(
    path: &std::path::Path,
    password: Option<&str>,
    key: &str,
    meta: &SecretMeta,
    value: &str,
) -> anyhow::Result<()> {
    if !valid_secret_key(key) {
        anyhow::bail!(crate::i18n::t("err.config.invalid_key_chars"));
    }
    let mut root = read_secrets_value(path, password)?;
    if !root.get("tokens").map(|v| v.is_object()).unwrap_or(false) {
        root["tokens"] = serde_json::json!({});
    }
    let known = root["tokens"].get(key).and_then(|v| v.as_str()).is_some();
    if value.is_empty() && !known {
        anyhow::bail!(crate::i18n::t("webui.err.empty_value"));
    }
    if !value.is_empty() {
        root["tokens"][key] = serde_json::json!(value);
    }
    if !root.get("meta").map(|v| v.is_object()).unwrap_or(false) {
        root["meta"] = serde_json::json!({});
    }
    root["meta"][key] = serde_json::to_value(meta)?;
    // The line of description used to live on its own; keep that half in step
    // so a version that only knows the old shape still says what this is
    if !root
        .get("descriptions")
        .map(|v| v.is_object())
        .unwrap_or(false)
    {
        root["descriptions"] = serde_json::json!({});
    }
    root["descriptions"][key] = serde_json::json!(meta.desc);
    write_secrets_value(path, password, &root)
}

/// Everything the store knows about one secret, except its value
pub fn secret_meta(
    path: &std::path::Path,
    password: Option<&str>,
    key: &str,
) -> anyhow::Result<Option<SecretMeta>> {
    Ok(list_secrets(path, password)?
        .into_iter()
        .find(|(k, _)| k == key)
        .map(|(_, m)| m))
}

/// The shape the secrets file is in. Bumped when the names inside change.
///
/// Kept in the file itself rather than beside it, because the file can be
/// carried to another machine on its own -- and a copy that arrives already
/// reshaped must not be reshaped a second time
const SECRETS_SHAPE: u64 = 2;

/// Bring a secrets file written by an earlier version up to date.
///
/// Names used to be one flat word each, and which of them a desk could
/// use was a list kept in the settings. Now the name says it: a secret a
/// script can ask for belongs to one desk and carries its name, and the
/// program's own credentials stand behind a `/`. So:
///
/// - `provider_x` and `notify_x`, which only the program ever reads, become
///   `provider/x` and `notify/x`;
/// - every other name is **copied** to `<desk>.<name>` for each
///   desk that was allowed to use it, and the original is left where it
///   is -- a copy rather than a move, because two desks may have shared
///   one, and because a name nobody listed still belongs to whoever wrote it.
///
/// A copy keeps whether an AI could use it (it could, if a desk listed
/// it) and leaves the list of sites empty, which is the one thing this cannot
/// guess: nothing records where a password was being typed. The first attempt
/// to use one says so and points at the setting.
///
/// This runs apart from the ordinary migration steps because those work on a
/// JSON file with no password; this one has to be able to open an encrypted
/// store, which only becomes possible once the person has said the word.
pub fn migrate_secrets(
    path: &std::path::Path,
    password: Option<&str>,
    desks: &[Desk],
) -> anyhow::Result<bool> {
    if !path.exists() {
        return Ok(false);
    }
    let mut root = read_secrets_value(path, password)?;
    if root.get("secrets_shape").and_then(|v| v.as_u64()).unwrap_or(1) >= SECRETS_SHAPE {
        return Ok(false);
    }
    let Some(tokens) = root.get("tokens").and_then(|v| v.as_object()).cloned() else {
        root["secrets_shape"] = serde_json::json!(SECRETS_SHAPE);
        write_secrets_value(path, password, &root)?;
        return Ok(false);
    };
    let descs = root.get("descriptions").and_then(|v| v.as_object()).cloned();
    let desc_of = |k: &str| {
        descs
            .as_ref()
            .and_then(|d| d.get(k))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };

    let mut renames: Vec<(String, String)> = Vec::new();
    let mut copies: Vec<(String, String, SecretMeta)> = Vec::new();
    for key in tokens.keys() {
        if key.contains('/') || key.contains('.') {
            continue; // already in the new shape
        }
        if let Some(rest) = key.strip_prefix("provider_") {
            renames.push((key.clone(), format!("provider/{rest}")));
            continue;
        }
        if let Some(rest) = key.strip_prefix("notify_") {
            renames.push((key.clone(), format!("notify/{rest}")));
            continue;
        }
        for desk in desks {
            let allowed = desk.secrets_allow_all || desk.secrets_allow.iter().any(|k| k == key);
            if !allowed || desk.id.is_empty() {
                continue;
            }
            copies.push((
                key.clone(),
                desk_secret_key(&desk.id, key),
                SecretMeta {
                    // It was already usable by whatever the desk set
                    // going, an AI's turn included. Where a password may be
                    // typed is the part that was never asked, and is asked now
                    human: true,
                    ai: true,
                    urls: Vec::new(),
                    desc: desc_of(key),
                },
            ));
        }
    }

    for (from, to) in &renames {
        let val = tokens.get(from).cloned().unwrap_or_default();
        root["tokens"][to] = val;
        if let Some(t) = root["tokens"].as_object_mut() {
            t.remove(from);
        }
        let d = desc_of(from);
        for side in ["descriptions", "meta"] {
            if let Some(m) = root.get_mut(side).and_then(|v| v.as_object_mut()) {
                m.remove(from);
            }
        }
        root["descriptions"][to] = serde_json::json!(d);
        if !root.get("meta").map(|v| v.is_object()).unwrap_or(false) {
            root["meta"] = serde_json::json!({});
        }
        root["meta"][to] = serde_json::to_value(SecretMeta { desc: d, ..Default::default() })?;
    }
    for (from, to, meta) in &copies {
        if root["tokens"].get(to).is_some() {
            continue; // somebody has already made this one
        }
        root["tokens"][to] = tokens.get(from).cloned().unwrap_or_default();
        if !root.get("meta").map(|v| v.is_object()).unwrap_or(false) {
            root["meta"] = serde_json::json!({});
        }
        root["meta"][to] = serde_json::to_value(meta)?;
        root["descriptions"][to] = serde_json::json!(meta.desc);
    }
    root["secrets_shape"] = serde_json::json!(SECRETS_SHAPE);
    write_secrets_value(path, password, &root)?;
    Ok(!renames.is_empty() || !copies.is_empty())
}

/// Delete a secret
pub fn delete_secret(
    path: &std::path::Path,
    password: Option<&str>,
    key: &str,
) -> anyhow::Result<()> {
    let mut root = read_secrets_value(path, password)?;
    if let Some(t) = root.get_mut("tokens").and_then(|v| v.as_object_mut()) {
        t.shift_remove(key);
    }
    for side in ["descriptions", "meta"] {
        if let Some(d) = root.get_mut(side).and_then(|v| v.as_object_mut()) {
            d.shift_remove(key);
        }
    }
    write_secrets_value(path, password, &root)
}

/// A desk entry inside config.json. Either inline tabs or a reference to a definition file
#[derive(Clone, Debug, Deserialize)]
pub struct DeskSpec {
    pub name: String,
    /// What this desk is called by everything that is not a person: the
    /// name its secrets are filed under, and the one that survives renaming
    /// the desk on screen. Filled in from the display name when absent,
    /// the same way a tab's is (see [`settle_desk_ids`])
    #[serde(default)]
    pub id: Option<String>,
    /// Who this desk is, whatever it is called and whatever its id says:
    /// what everything kept about it outside its entry is kept under, and what
    /// work that takes a while holds on to (see [`TabConfig::uid`] for why a
    /// name will not do). Written by the app when the desk is made
    #[serde(default)]
    pub uid: Option<String>,
    /// Reference to a desk definition file (e.g. "desks/projectx.json")
    #[serde(default)]
    pub file: Option<String>,
    /// Inline definition
    #[serde(default)]
    pub folders: Vec<FolderConfig>,
    /// Tabs written directly here, the way they were before folders existed.
    ///
    /// Kept because a settings file outlives the version that wrote it. When
    /// this shape stopped being read, every tab in a file from the older
    /// version stopped existing -- no error, no warning, a desk that
    /// simply opened empty. Reading them and folding them into the first
    /// folder is what upgrading should have done in the first place.
    #[serde(default)]
    pub tabs: Vec<TabConfig>,

    /// Automation shared across this desk (used when a tab doesn't specify its own)
    #[serde(default)]
    pub automation: Option<String>,
    /// Browsers opened alongside this desk. Referred to by id from automation
    #[serde(default)]
    pub browsers: Vec<BrowserConfig>,
    #[serde(default)]
    pub lua: Option<String>,
    /// Secret keys this desk's rally is allowed to use (default is empty = deny all)
    #[serde(default)]
    pub secrets_allow: Vec<String>,
    /// Allow all secrets, knowingly accepting the risk
    #[serde(default)]
    pub secrets_allow_all: bool,
    /// Stop conditions (the referee). Read by built-in controllers such as browser-operation mode
    #[serde(default)]
    pub stops: Vec<StopCond>,

    // Everything below is this desk's alone. There is no app answer behind any
    // of it: a desk that registered no notification destination reaches none.
    // The desks exist to keep two accounts apart, and an answer inherited from
    // the app until somebody thinks to untick it is the one that walks across.
    // The AIs are the app's (`Config::providers` and its neighbours), on
    // purpose: one list, one set of agreements, one road for every question

    /// Notification destinations (Lua can only send to destinations registered
    /// here). A value written `@name` is read from the secret store, so a
    /// webhook is not kept in the settings file in the clear
    #[serde(default)]
    pub notify: std::collections::HashMap<String, crate::notify::Destination>,
    /// The destination an unnamed `shikisha.notify(text)` reaches. Unset with
    /// exactly one destination registered, that one serves
    #[serde(default)]
    pub primary_notify: Option<String>,
    /// What automation running here may reach outside the terminal: the named
    /// file and HTTP gateways, and the folders and hosts raw paths are allowed
    /// in. Empty means nothing
    #[serde(default)]
    pub capabilities: crate::caps::CapabilitySpec,
    /// Who may call which automation command here. Only the rows somebody
    /// changed are written; every other command answers from the defaults in
    /// `grants.rs`, so a command added later arrives with the answer its
    /// author chose
    #[serde(default)]
    pub automation_permissions: crate::grants::GrantSpec,
    /// The repositories worked on in this desk. This desk's own: the same
    /// repository in another desk is another project there, with its own
    /// setup, so a change made from one desk never reaches the other.
    /// Empty until something is written down, and folders are still matched to
    /// a repository by asking git while it is.
    ///
    /// What git does -- the protected branches, the prompts -- is each
    /// project's ([`ProjectSpec::git`]), not the desk's: a desk that held one
    /// answer for every repository on it was carried over to its projects by
    /// `migrate::to_0_18_0`
    #[serde(default)]
    pub projects: Vec<ProjectSpec>,
    /// What writes the names and summaries of the folders that ask for them
    /// (`auto_label`): an assistant AI by name ("claude", "codex", "gemini"),
    /// or `model <connection>/<model>` for one of the app's model
    /// connections. Unset is what the app says ([`Config::summary_ai`])
    #[serde(default)]
    pub summary_ai: Option<String>,
    /// Whether a folder that names itself also renames its branch, the once,
    /// while that branch is still the name this app drew and has never been
    /// pushed (see [`crate::worktree::auto_rename_plan`]). Absent is yes
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rename_branch: Option<bool>,
}

/// Contents of a desk definition file (desks/*.json)
#[derive(Debug, Deserialize)]
pub struct DeskFile {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub folders: Vec<FolderConfig>,
    /// Tabs written directly here, the way they were before folders existed.
    ///
    /// Kept because a settings file outlives the version that wrote it. When
    /// this shape stopped being read, every tab in a file from the older
    /// version stopped existing -- no error, no warning, a desk that
    /// simply opened empty. Reading them and folding them into the first
    /// folder is what upgrading should have done in the first place.
    #[serde(default)]
    pub tabs: Vec<TabConfig>,

    /// Automation shared across this desk
    #[serde(default)]
    pub automation: Option<String>,
    #[serde(default)]
    pub lua: Option<String>,
    #[serde(default)]
    pub secrets_allow: Vec<String>,
    #[serde(default)]
    pub secrets_allow_all: bool,
    #[serde(default)]
    pub stops: Vec<StopCond>,
}

/// Stop conditions (the referee). Held per desk. Evaluated top to bottom; the first match wins.
/// Defines "when this collaboration ends (success/failure)". Can span multiple participants (tabs)
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct StopCond {
    /// Kind of monitoring: screen|css|xpath|console|rounds|time|tokens
    pub when: String,
    /// Tab id being watched (for screen/css/xpath/console; defaults to the target being operated)
    #[serde(default)]
    pub tab: Option<String>,
    /// String pattern (screen = browser body text, console = tab output)
    #[serde(default)]
    pub pattern: Option<String>,
    /// Selector (for css/xpath; either "#id" or an xpath string)
    #[serde(default)]
    pub sel: Option<String>,
    /// Threshold (rounds = count, tokens = estimate)
    #[serde(default)]
    pub max: Option<i64>,
    /// Seconds (for time)
    #[serde(default)]
    pub sec: Option<i64>,
    /// Verdict: "success" | "fail"
    #[serde(default)]
    pub outcome: String,
    /// Exit code
    #[serde(default)]
    pub code: i32,
    /// Reason (human-readable, kept in the record)
    #[serde(default)]
    pub reason: Option<String>,
}

/// Turn the list of stop conditions into a Lua table literal to pass to the built-in controller.
/// Strings are quoted safely as if by %q (done on the Rust side, not via Lua's string.format)
pub fn stops_to_lua(stops: &[StopCond]) -> String {
    fn q(s: &str) -> String {
        let mut out = String::with_capacity(s.len() + 2);
        out.push('"');
        for c in s.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                _ => out.push(c),
            }
        }
        out.push('"');
        out
    }
    let mut b = String::from("{\n");
    for s in stops {
        if s.when.trim().is_empty() {
            continue;
        }
        b.push_str("  { when=");
        b.push_str(&q(&s.when));
        if let Some(t) = &s.tab {
            b.push_str(", tab=");
            b.push_str(&q(t));
        }
        if let Some(p) = &s.pattern {
            b.push_str(", pattern=");
            b.push_str(&q(p));
        }
        if let Some(sel) = &s.sel {
            b.push_str(", sel=");
            b.push_str(&q(sel));
        }
        if let Some(m) = s.max {
            b.push_str(&format!(", max={m}"));
        }
        if let Some(sec) = s.sec {
            b.push_str(&format!(", sec={sec}"));
        }
        let outcome = if s.outcome.is_empty() { "success" } else { &s.outcome };
        b.push_str(", outcome=");
        b.push_str(&q(outcome));
        b.push_str(&format!(", code={}", s.code));
        b.push_str(", reason=");
        b.push_str(&q(s.reason.as_deref().unwrap_or("")));
        b.push_str(" },\n");
    }
    b.push('}');
    b
}

/// Controls shown above the browser. Just holds which ones to show.
///
/// All false by default = nothing shown. Doesn't crowd a project's screen with
/// controls it doesn't need. The user picks each one individually
#[derive(Debug, Clone, Copy, Deserialize, Default, PartialEq, Eq)]
pub struct NavSpec {
    #[serde(default)]
    pub back: bool,
    #[serde(default)]
    pub forward: bool,
    #[serde(default)]
    pub reload: bool,
    /// The tools for somebody building the page, in the bar's menu (⋯): the
    /// reload that fetches it all again, picking parts of the page for an AI,
    /// DevTools, and the page's source and DOM as it stands. A setting written
    /// before this, with the old `reload_hard` switch, is read without it
    #[serde(default)]
    pub develop: bool,
    /// The bar's menu (⋯), at the end of the row: the search and the
    /// downloads, and the tools above when `develop` is chosen. Without it the
    /// search is Ctrl+F, the downloads open by themselves, and the tools are on
    /// the page tab's right-click
    #[serde(default)]
    pub menu: bool,
    /// URL bar. Lets a person navigate to any page
    #[serde(default)]
    pub url: bool,
    /// The switch for how a press on the phone's picture of the page is meant
    /// (a click where the finger is, or a finger that moves a pointer). Only
    /// ever drawn for somebody watching from a phone; in the window there is a
    /// mouse and nothing to choose
    #[serde(default)]
    pub point: bool,
    /// The search for words on the page: its button on the bar, and Ctrl+F
    /// and F3 opening the board's search row. Off, the keys are left to the
    /// browser's own small search box
    #[serde(default)]
    pub find: bool,
}

impl NavSpec {
    /// If none are shown, the bar itself isn't needed
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Show all of them. Used when the spec is omitted, as in `browser_nav(id)`
    pub fn all() -> Self {
        Self { back: true, forward: true, reload: true, develop: true, url: true, point: true, find: true, menu: true }
    }
}

/// The banner shown below a page.
///
/// Its mere presence means "show it". Unlike the nav bar, it needs actual text,
/// so a plain show/hide boolean isn't enough
#[derive(Debug, Clone, Deserialize, Default, PartialEq, Eq)]
pub struct AskSpec {
    /// Text shown on the left of the banner
    #[serde(default)]
    pub text: String,
    /// Button label. Uses the default wording if empty
    #[serde(default)]
    pub label: String,
}

/// A single browser opened alongside the desk
#[derive(Debug, Clone, Deserialize)]
pub struct BrowserConfig {
    /// Name referred to from automation (e.g. "br")
    pub id: String,
    /// URL opened initially. http/https only
    pub url: String,
    /// Browser profile name (defaults to "default"). Ignored if private is true
    #[serde(default)]
    pub browser_profile: Option<String>,
    /// Private (disposable) browser
    #[serde(default)]
    pub private: bool,
    /// What this page calls itself. Falls back to the app-wide setting
    #[serde(default)]
    pub user_agent: Option<String>,
}

#[derive(Debug, Deserialize, Clone, Default)]
pub struct TabConfig {
    /// Tab name (generated from the command name if omitted). A name of
    /// nothing but spaces is no name: written so by an ask that named none,
    /// it gave the tab a different title on launch than the one it was
    /// matched by when the settings were read again, and every save of the
    /// settings started that tab anew (2026-10-20)
    #[serde(default, deserialize_with = "blank_is_none")]
    pub name: Option<String>,
    /// Name referred to from automation (optional). Setting this means renaming the
    /// tab won't break scripts. If omitted, the tab can be referred to by its name
    #[serde(default)]
    pub id: Option<String>,
    /// Who this tab is, for as long as it exists ([`tab_uid`]). The name above
    /// is what it is called and can be handed to the next tab once this one
    /// is closed; this never is, so everything kept about a tab beyond its
    /// life is kept under this. Written by the app when the tab is made,
    /// never shown and never typed
    #[serde(default)]
    pub uid: Option<String>,
    /// Launch command: "ssh user@host" or ["ssh", "user@host"]
    pub command: CommandSpec,
    /// Explicit detection profile (auto-selected from the command name if omitted)
    pub profile: Option<String>,
    /// Input lock (soft lock). Prevents accidental input into a mid-pipeline tab.
    /// Can be released at runtime with Ctrl+B l or by clicking the lock icon
    #[serde(default)]
    pub locked: bool,
    /// Automatically restart when the child process exits.
    /// Used to recover from an SSH disconnect or after a CLI tool self-updates
    #[serde(default)]
    pub auto_restart: bool,
    /// How a split row is divided, and which tab is in each pane, by the name
    /// automation calls it (`layout::Kept`). Only a split row has one.
    ///
    /// Written by name rather than by row number because a row number means
    /// whatever is in that row this minute, and this outlives the minute. A
    /// pane whose tab is gone comes back empty, with the arrangement's shape
    /// unchanged -- the position is what somebody learned
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panes: Option<crate::layout::Kept>,
    /// A conversation id to resume at launch, instead of starting a new one.
    /// Written by the Vault when a past conversation is reopened; the CLI is
    /// asked to resume it through the same resume flags a restart would use
    #[serde(default)]
    pub resume: Option<String>,
    /// Whether this tab comes back to the conversation it was having when the
    /// app last closed (default: yes).
    ///
    /// The shape of the screen is put back either way -- panes are furniture.
    /// This is about the contents, which is a different promise: the CLI is
    /// handed the id it was running and asked to resume it, so what is on
    /// screen after reopening the app is the conversation itself, not an empty
    /// prompt. Per tab, because the answer differs per tab: the one you live in
    /// all day should come back, and a scratch tab you keep for one-off
    /// questions is better off clean
    #[serde(default)]
    pub restore_conversation: Option<bool>,
    /// Scrollback line count (defaults to 5000)
    #[serde(default)]
    pub scrollback: Option<usize>,
    /// Character encoding ("shift_jis" etc). Defaults to UTF-8
    #[serde(default)]
    pub encoding: Option<String>,
    /// Save the session log under logs/
    #[serde(default)]
    pub log: bool,
    /// Notification destination to ping each time this tab's AI finishes a
    /// response (a beginner-friendly shortcut for an on_done that calls notify).
    #[serde(default)]
    pub notify_on_done: Option<String>,
    /// Whether that notification carries a link back: a page with this tab's
    /// answer and a box to reply in.
    ///
    /// Off unless asked for, because it is the difference between telling
    /// somebody something and letting them answer. Whoever can reach the link
    /// can type into this tab -- which, for a subscription that forbids
    /// sharing an account, is a term of that subscription and not only a
    /// question of trust.
    #[serde(default)]
    pub notify_reply: bool,
    /// Also notify when this tab's AI stops to ask something (an approval, a
    /// choice) and waits for a person. A setting of its own beside the one
    /// for a finished answer: the two are different moments, and somebody
    /// who wants to hear of one has not said they want to hear of the other
    #[serde(default)]
    pub notify_ask: bool,
    /// Automation dedicated to this tab (matched with the highest priority).
    /// A directory means per-event files; a .lua file means function definitions
    #[serde(default)]
    pub automation: Option<String>,
    /// Old name. Used when automation is not set
    #[serde(default)]
    pub lua: Option<String>,
    /// Controls shown on a browser tab (back/forward/reload/URL bar).
    /// Meaningless for a terminal tab, so it's not read there
    #[serde(default)]
    pub nav: Option<NavSpec>,
    /// What this browser tab calls itself. Falls back to the app-wide setting.
    /// Per tab, because one page can need a name another must not have: a site
    /// that will not sign you in unless you are Chrome, beside a site that
    /// serves something different to anything calling itself Chrome
    #[serde(default)]
    pub user_agent: Option<String>,
    /// On a browser tab: the models a goal written in plain words is carried
    /// out by on this page. Either one left unset is the app's
    /// ([`app_words`]), and failing that the assistant AI
    #[serde(default, flatten)]
    pub words: WordsModels,
    /// Banner shown below a browser tab (text and button label)
    #[serde(default)]
    pub ask: Option<AskSpec>,
    /// Browser profile name (the box holding cookies/login). Defaults to "default".
    /// Tabs sharing a profile name share login state, the same idea as Chrome's "person".
    /// Ignored when private is true
    #[serde(default)]
    pub browser_profile: Option<String>,
    /// Private (disposable) browser. When true, opens in a temporary area that
    /// keeps no cookies/history and is wiped on close. browser_profile is unused in that case
    #[serde(default)]
    pub private: bool,
    /// Everything about a built-in server connection that will not fit in
    /// `ssh://user@host:port`.
    ///
    /// Absent for every other kind of tab, and absent for a server that only
    /// needs an address and a password -- which is most of them. It exists so
    /// that the address stays readable in the one place a person looks for it
    #[serde(default)]
    pub server: Option<ServerSpec>,
    /// For a git tab: the git account it fetches, pulls and pushes with -- one
    /// of the app's `git_accounts` by name, or [`THIS_PC`]. Chosen on the
    /// tab and never worked out for it
    #[serde(default)]
    pub git_account: Option<String>,
    /// For a Claude Code or Codex tab on this PC: which of the app's
    /// `ai_accounts` it runs as, by id. Absent is the CLI as it is signed in
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_account: Option<String>,
    /// For a Claude Code or OpenCode tab on this PC: the model connection it
    /// works through, as `connection/model` -- one of the app's `providers`
    /// and a model of it ([`crate::aiconn`]). Absent is the CLI with the
    /// service it is signed in to
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection: Option<String>,
    /// Child tabs for display purposes (forwarding relationships are decided by Lua; this is display hierarchy only)
    #[serde(default)]
    pub children: Vec<TabConfig>,
}

/// A built-in server connection, beyond its address.
///
/// None of it is a secret. A private key is named by its path, and what opens
/// that key -- like the password -- is filed in the vault under the desk
/// and the tab, so these settings can be read, copied and shared without
/// carrying a credential with them
#[derive(Debug, Deserialize, serde::Serialize, Clone, Default, PartialEq, Eq)]
pub struct ServerSpec {
    /// A private key file to authenticate with. Absent means the stored
    /// password is used instead -- the two are a choice, not a fallback chain,
    /// so that "why did it ask for a password" always has one answer
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// A server to reach this one *through*, when it is not reachable directly
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jump: Option<JumpSpec>,
    /// Seconds between keepalive packets, for a network that drops a
    /// connection that has been quiet. Absent or 0 means none are sent
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keepalive: Option<u64>,
    /// What to run on the far end to serve files, for a server where the file
    /// service has to be started as somebody else. Absent -- the ordinary case
    /// -- asks the server for its own file service
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_command: Option<String>,
    /// The folder the file lists open at, on the far end. Absent starts where
    /// the server puts you when you sign in
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_dir: Option<String>,
}

/// The server a connection is made through.
///
/// Its own address and its own credential: a machine that can be reached from
/// the outside, standing in front of one that cannot
#[derive(Debug, Deserialize, serde::Serialize, Clone, Default, PartialEq, Eq)]
pub struct JumpSpec {
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub port: Option<u16>,
    #[serde(default)]
    pub user: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

/// A folder, and the tabs that work in it.
///
/// The folder is written here and nowhere else. A tab used to carry its own,
/// which meant a reviewer could be pointed at a different folder from the tab
/// it was reviewing -- two AIs in one desk looking at different files,
/// with nothing on screen to say so. There is now one folder per group and no
/// field on a tab to disagree with it.
///
/// A group is not something anyone has to make. Tabs written without one land
/// in a single group with no name, which is drawn as no heading at all, so a
/// person who has never heard the word still has one.
#[derive(Debug, Deserialize, Clone, Default)]
pub struct FolderConfig {
    /// Keep this folder ahead of its siblings in the board.
    #[serde(default)]
    pub keep_first: bool,
    /// Keep its definition and files, but do not launch its tabs.
    #[serde(default)]
    pub parked: bool,
    /// Shown as the heading, when there is more than one group. Absent means
    /// the folder speaks for itself (its branch, or its last path component)
    #[serde(default)]
    pub name: Option<String>,
    /// Name referred to from automation. As with a tab, setting it means
    /// renaming the group won't break scripts
    #[serde(default)]
    pub id: Option<String>,
    /// The folder every tab in here starts in. A relative path is resolved
    /// against the app's own folder, so `"."` is that folder and a settings
    /// file carried to another PC lands beside the app there too.
    ///
    /// Absent means nowhere, and a tab that would run a program here is held
    /// rather than started (see `TabOptions::hold`). It used to mean "beside
    /// the app", which was never a folder anybody chose: what it really came
    /// to was the folder the app itself had been started from, so the same tab
    /// worked in one place from the shortcut and another from a script, and
    /// nothing on screen ever said which.
    /// A folder inside Docker/WSL cannot be named this way (use the command's
    /// own -w / --cd)
    #[serde(default)]
    pub cwd: Option<String>,
    /// Where this folder came from, so a machine that does not have it can make
    /// it. Written when it is made; asked of a person only when it is absent
    #[serde(default)]
    pub source: Option<SourceSpec>,
    /// The project this folder is a piece of, by name. Absent is the old
    /// answer: work it out by asking git which checkout this folder shares a
    /// repository with
    #[serde(default)]
    pub project: Option<String>,
    /// The issue or pull request this folder was made to work on, written
    /// `issue:owner/name#12` or `pr:owner/name#12`. Lets the Issue tab say a
    /// worktree already exists for it, and open that one instead of a second
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work_item: Option<String>,
    /// A few sentences on what is being done in here, shown when the pointer
    /// rests on the folder and on the card of a device without one. Written by
    /// a person, or -- while `auto_label` is on -- from what its AIs are asked
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Whether the name and the summary are written from what the AIs in this
    /// folder are asked. A person writing either one takes this off, so what
    /// they wrote is not written over
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto_label: bool,
    /// The AI tab that made this worktree (`worktree_add`), by its id then.
    /// Absent for one a person made. What its card wears, and what lets an AI
    /// remove it again (`worktree_remove`): an AI clears up after AIs only
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made_by: Option<String>,
    /// The machine this folder is on, by the name in `hosts`. Absent is this
    /// one. A folder somewhere else is not missing from this machine -- it was
    /// never meant to be here -- so nothing about it is repaired or offered
    #[serde(default)]
    pub host: Option<String>,
    /// For a folder on a MicroVM: which one of that entry's machines it is on.
    /// Every worktree there is a machine of its own, so the entry alone does
    /// not say where the folder is
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sandbox: Option<String>,
    /// The branches this folder will not commit straight onto, when it wants
    /// something other than its project's answer ([`ProjectSpec::git`]).
    /// Absent means it follows that one; an empty list means this folder
    /// guards nothing
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protect: Option<Vec<String>>,
    #[serde(default)]
    pub tabs: Vec<TabConfig>,
}

/// Where a working folder came from.
///
/// Settings are shared between machines, and a folder named only by its path is
/// a folder the second machine cannot make. What it takes to make one again is
/// three facts, so they are written down at the moment it is made rather than
/// asked for later — nobody should have to remember which branch a folder held
/// six weeks ago, and nothing else in the settings can be asked.
///
/// The repository is named by its **remote URL**, never by the folder it was
/// cut from: a path is the thing that differs between machines, which is the
/// problem this exists to solve. The URL is the same everywhere.
///
/// Every field is optional so that a half-written one — this file gets edited
/// by hand — costs its own folder rather than the whole settings file.
#[derive(Debug, Deserialize, serde::Serialize, Clone, Default, PartialEq, Eq)]
pub struct SourceSpec {
    /// The repository's remote, without credentials. Never a path
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    /// The branch this folder holds, spelled exactly as git spells it —
    /// slashes and all. The folder's `name` is a label and flattens
    /// `work/2` to `work-2`, which cannot be turned back into a branch
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// What the branch grew from, for the case where it no longer exists
    /// anywhere and has to be started again
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// `"folder"` for a working folder that is deliberately not a repository.
    /// Recorded so that the one question is asked once and never again
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The branch name this app drew when nobody had one in mind, while it is
    /// still the name the folder is on.
    ///
    /// A drawn name (`mighty-gannet`) is a placeholder until the work has a
    /// title, so it is the one name an AI may write over later
    /// ([`crate::worktree::auto_rename_plan`]). A name a person typed is never
    /// here, and this is dropped the moment the branch is called something
    /// else -- by the rename itself, or by anybody at a command line -- so the
    /// offer is made once and to a folder nobody has decided about
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn: Option<String>,
}

/// The same, read: what is actually known about where a folder came from.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Source {
    /// A branch of a repository, with everything needed to expand it anywhere
    Worktree { origin: String, branch: String, base: String },
    /// An ordinary folder, said so on purpose
    Plain,
    /// Nothing was written down. The one case that has to ask a person —
    /// settings written by hand, or a folder made before any of this existed
    #[default]
    Unknown,
}

impl SourceSpec {
    /// What this amounts to, with the half-written cases folded into
    /// "nobody said".
    pub fn read(&self) -> Source {
        if self.kind.as_deref() == Some("folder") {
            return Source::Plain;
        }
        let some = |v: &Option<String>| {
            v.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
        };
        match (some(&self.origin), some(&self.branch)) {
            (Some(origin), Some(branch)) => Source::Worktree {
                origin,
                branch,
                base: some(&self.base).unwrap_or_default(),
            },
            _ => Source::Unknown,
        }
    }

    /// An ordinary folder, recorded as one.
    pub fn plain() -> Self {
        Self { kind: Some("folder".into()), ..Default::default() }
    }

    /// A branch of a repository, recorded as one.
    pub fn worktree(origin: &str, branch: &str, base: &str) -> Self {
        Self {
            origin: Some(origin.to_string()),
            branch: Some(branch.to_string()),
            base: (!base.trim().is_empty()).then(|| base.to_string()),
            kind: None,
            drawn: None,
        }
    }
}

#[derive(Debug, Deserialize, Clone)]
#[serde(untagged)]
pub enum CommandSpec {
    Line(String),
    Argv(Vec<String>),
}

impl Default for CommandSpec {
    /// The nothing-written state. argv ends up empty
    fn default() -> Self {
        CommandSpec::Argv(Vec::new())
    }
}

impl CommandSpec {
    /// Normalize a whitespace-separated string or an array into argv.
    /// Use the array form if a path contains whitespace
    pub fn argv(&self) -> Vec<String> {
        match self {
            CommandSpec::Line(s) => s.split_whitespace().map(str::to_string).collect(),
            CommandSpec::Argv(v) => v.clone(),
        }
    }
}

/// A working folder resolved at launch time: its path is a real one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Folder {
    pub keep_first: bool,
    pub parked: bool,
    pub name: Option<String>,
    pub id: Option<String>,
    /// The machine it is on, already looked up. None is this one
    pub host: Option<HostSpec>,
    /// Where its tabs start. Absent means nowhere: a tab here that would run a
    /// program is held instead of started (see `TabOptions::hold`)
    pub cwd: Option<std::path::PathBuf>,
    /// What it would take to make this folder on a machine that does not have
    /// it. [`Source::Unknown`] is the case that has to ask
    pub source: Source,
    /// The branches a commit made from here refuses to land on. Already the
    /// whole answer -- what this folder said, or what its project said for
    /// the folders that said nothing, or the app's own for a folder in no
    /// project -- so that nothing downstream has to know there were three
    /// places to ask
    pub protect: Vec<String>,
    /// The project it says it is a piece of, by name, when it says
    pub project: Option<String>,
    /// The issue or pull request it was made for (see [`FolderConfig::work_item`])
    pub work_item: Option<String>,
    /// What is being done in it (see [`FolderConfig::summary`])
    pub summary: Option<String>,
    /// Whether its name and summary are written from what its AIs are asked
    pub auto_label: bool,
    /// The AI tab that made it, when an AI did (see [`FolderConfig::made_by`])
    pub made_by: Option<String>,
    /// The branch name this app drew for it, while the folder is still on it
    /// (see [`SourceSpec::drawn`]). The one name the work may write over
    pub drawn: Option<String>,
}

/// A desk resolved at launch time (tabs are flattened; depth preserves the hierarchy)
#[derive(Default)]
pub struct Desk {
    pub name: String,
    /// What automation and the secret store call this desk. Unique across
    /// the settings, and unchanged by renaming what is on screen
    pub id: String,
    /// Who this desk is ([`DeskSpec::uid`]): never another desk's, whatever
    /// either is called or given as its id
    pub uid: String,
    /// The folders this desk works in. Always at least one, so that
    /// nothing downstream has to answer "what if a tab is in none"
    pub folders: Vec<Folder>,
    pub tabs: Vec<FlatTab>,
    /// Automation at the desk level
    pub automation: Option<String>,
    /// Browsers opened alongside it
    pub browsers: Vec<BrowserConfig>,
    /// Secret keys this desk's rally is allowed to use (default is empty = deny all)
    pub secrets_allow: Vec<String>,
    /// Allow all secrets, knowingly accepting the risk
    pub secrets_allow_all: bool,
    /// Stop conditions (the referee)
    pub stops: Vec<StopCond>,
    /// This desk's notification destinations, as written: an `@name` value is
    /// still a name here, read from the store when the desk is handed over
    /// (see [`desk_notify`])
    pub notify: std::collections::HashMap<String, crate::notify::Destination>,
    /// Where an unnamed notify goes from here
    pub primary_notify: Option<String>,
    /// What automation running here may reach outside the terminal
    pub capabilities: crate::caps::CapabilitySpec,
    /// Who may call which automation command here. Rows it does not mention
    /// answer from the defaults in `grants.rs`
    pub automation_permissions: crate::grants::GrantSpec,
    /// The app's git accounts (see [`Desk::git_use`]): the same list on every
    /// desk, carried here so a desk answers about its folders by itself
    pub git_accounts: Vec<GitAccountSpec>,
    /// This desk's projects (see [`Desk::project_of`])
    pub projects: Vec<ProjectSpec>,
    /// What writes the folders' automatic names (see [`DeskSpec::summary_ai`])
    pub summary_ai: Option<String>,
    /// Whether those names reach the branch as well (see
    /// [`DeskSpec::rename_branch`]). Absent is yes
    pub rename_branch: Option<bool>,
}

/// A value that may be written `@name`: the secret by that name, or the value
/// itself. A name with nothing stored under it is empty, which the far end
/// refuses in its own words rather than being handed something invented
fn deref_secret(v: &str, look: &dyn Fn(&str) -> Option<String>) -> String {
    match v.strip_prefix('@') {
        Some(k) => look(k).unwrap_or_default(),
        None => v.to_string(),
    }
}

/// This desk's notification destinations, with every `@name` read from the
/// secret store. `look` is the store's own door
pub fn desk_notify(
    desk: &Desk,
    look: &dyn Fn(&str) -> Option<String>,
) -> std::collections::HashMap<String, crate::notify::Destination> {
    let mut map = desk.notify.clone();
    for d in map.values_mut() {
        match d {
            crate::notify::Destination::Slack { webhook }
            | crate::notify::Destination::Discord { webhook } => *webhook = deref_secret(webhook, look),
            crate::notify::Destination::Telegram { token, chat_id } => {
                *token = deref_secret(token, look);
                *chat_id = deref_secret(chat_id, look);
            }
            // Nothing to keep secret: neither has an address or an account.
            crate::notify::Destination::Windows {} | crate::notify::Destination::Phone { .. } => {}
        }
    }
    map
}

/// The app's model connections, resolved into what one request needs.
/// A connection with no address is left out: there is nothing to ask
pub fn app_providers(
    cfg: &Config,
    look: &dyn Fn(&str) -> Option<String>,
) -> std::collections::HashMap<String, ProviderConn> {
    cfg.providers
        .iter()
        .filter_map(|(name, p)| provider_conn(p, look).map(|c| (name.clone(), c)))
        .collect()
}

/// One connection resolved. If `headers` is unset and there is an api_key, it
/// becomes an `Authorization: Bearer` header. Key decryption happens only here,
/// in the program -- a model tab's process is handed the result
pub fn provider_conn(p: &ProviderSpec, look: &dyn Fn(&str) -> Option<String>) -> Option<ProviderConn> {
    if p.base_url.trim().is_empty() {
        return None;
    }
    let api = api_named(p.api.as_deref());
    let mut headers = std::collections::HashMap::new();
    let mut secret_headers = Vec::new();
    if !p.headers.is_empty() {
        for (k, v) in &p.headers {
            if v.starts_with('@') {
                secret_headers.push(k.clone());
            }
            headers.insert(k.clone(), deref_secret(v, look));
        }
        secret_headers.sort();
    } else if let Some(key) = p.api_key.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let key = deref_secret(key, look);
        // The Messages API takes its key in `x-api-key`: Anthropic's own
        // service reads only that, and the services that copy the API take
        // it there too
        match api {
            API_MESSAGES => headers.insert("x-api-key".into(), key),
            _ => headers.insert("Authorization".into(), format!("Bearer {key}")),
        };
    }
    Some(ProviderConn {
        url: p.base_url.trim().to_string(),
        api: api.to_string(),
        speaks: match p.speaks.as_deref().map(str::trim) {
            Some(SPEAKS_CHOICE) => SPEAKS_CHOICE.to_string(),
            _ => SPEAKS_CHAT.to_string(),
        },
        headers,
        timeout: match p.timeout_sec.unwrap_or(PROVIDER_TIMEOUT_DEFAULT_SEC) {
            0 => None,
            secs => Some(std::time::Duration::from_secs(secs)),
        },
        // Fewer than two is no question at all; a limit that low is read as
        // a mistake in the file and the usual one is used
        max_choices: p.max_choices.filter(|n| *n >= 2).unwrap_or(DEFAULT_MAX_CHOICES),
        secret_headers,
    })
}

impl Desk {
    /// The browser tab written here that goes by `key`: the name its page is
    /// opened under, and the one automation addresses it by
    pub fn page_tab(&self, key: &str) -> Option<&FlatTab> {
        self.tabs
            .iter()
            .find(|t| browser_url_of(&t.cfg.command.argv()).is_some() && t.page_key() == key)
    }

    /// The models that carry out a goal written in plain words on the page
    /// `key`: the tab's own, and for whatever it leaves unset, the app's
    /// (the deciding AI). A page not written in the settings has only the
    /// app's. Whatever neither says is the assistant AI's
    pub fn words_models(&self, cfg: Option<&Config>, key: Option<&str>) -> WordsModels {
        self.words_models_as(
            key,
            &cfg.map(app_words).unwrap_or_default(),
            crate::bridge::assistant_model().as_deref(),
        )
    }

    /// [`Self::words_models`], with the app's models and the assistant AI
    /// given rather than looked for
    pub fn words_models_as(&self, key: Option<&str>, app: &WordsModels, assistant: Option<&str>) -> WordsModels {
        key.and_then(|k| self.page_tab(k))
            .map(|t| t.cfg.words.clone())
            .unwrap_or_default()
            .over(app)
            .or_assistant(assistant)
    }

    /// The working folder a tab belongs to. Everything about where it runs
    /// lives there, because a tab has nothing of its own to disagree with
    pub fn folder_of(&self, t: &FlatTab) -> Option<&Folder> {
        self.folders.get(t.folder)
    }

    /// Where a tab starts: its folder's path, because a tab has none of its own.
    pub fn cwd_of(&self, t: &FlatTab) -> Option<std::path::PathBuf> {
        self.folder_of(t).and_then(|f| f.cwd.clone())
    }

    /// The machine a tab's folder is on, by name. None is this PC
    pub fn machine_of(&self, t: &FlatTab) -> Option<String> {
        self.folder_of(t).and_then(|f| f.host.as_ref()).map(|h| h.name.clone())
    }

    /// The folder a place key names (see [`crate::uistate::place_key`]): that
    /// path on that machine, and a bare path only on this PC. What a key was
    /// made from is always one of these, so a folder of the same path on
    /// another machine is never it
    pub fn folder_at(&self, key: &Path) -> Option<&Folder> {
        self.folders.iter().find(|f| f.place().is_some_and(|p| crate::uistate::same_folder(&p, key)))
    }

    /// The folder a page or a tool names, which is how everything asked of a
    /// folder from outside finds it: by its place key, or by a bare path --
    /// what a page older than place keys sends, and what a tool types --
    /// which names that path on whichever machine has it
    /// ([`crate::uistate::is_place`]). Whether the folder is on another
    /// machine is read off the folder found, never off how it was named
    pub fn folder_named(&self, key: &Path) -> Option<&Folder> {
        self.folders.iter().find(|f| {
            f.cwd.as_deref().is_some_and(|c| crate::uistate::is_place(c, f.host.as_ref().map(|h| h.name.as_str()), key))
        })
    }
}

impl Folder {
    /// Its place key: its machine's name with its path, or its path when it
    /// is on this PC. None for a folder with no path
    pub fn place(&self) -> Option<std::path::PathBuf> {
        let cwd = self.cwd.as_deref()?;
        Some(std::path::PathBuf::from(crate::uistate::place_key(self.host.as_ref().map(|h| h.name.as_str()), cwd)))
    }
}

/// The connection a named machine stands for.
///
/// The address is written the way the world writes it, the same as a tab's, so
/// there is one spelling to learn. The password is not here and never is: it
/// is filed under `ssh/host/<name>/password`, worked out from the name so that
/// nobody has to write it down twice.
pub fn host_spec(host: &HostSpec) -> anyhow::Result<crate::ssh::Spec> {
    let argv = vec![host.at.trim().to_string()];
    let (addr, port, user) = ssh_endpoint(&argv)
        .ok_or_else(|| anyhow::anyhow!(crate::i18n::tp("err.host.address", &[("at", &host.at)])))?;
    Ok(crate::ssh::Spec {
        host: addr,
        port,
        user,
        password_key: Some(format!("ssh/host/{}/password", host.name)),
        key: host.key.as_deref().map(str::trim).filter(|k| !k.is_empty()).map(home_path),
        passphrase_key: Some(format!("ssh/host/{}/passphrase", host.name)),
        keepalive: Some(host.keepalive.unwrap_or(SSH_KEEPALIVE)).filter(|n| *n > 0),
        ..Default::default()
    })
}

/// A path written the way ssh's own files write one, `~` for this PC's home
pub fn home_path(p: &str) -> String {
    let home = ["USERPROFILE", "HOME"].iter().filter_map(|k| std::env::var(k).ok()).find(|h| !h.trim().is_empty());
    match (p.strip_prefix('~'), home) {
        (Some(rest), Some(h)) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            std::path::Path::new(h.trim()).join(rest.trim_start_matches(['/', '\\'])).display().to_string()
        }
        _ => p.to_string(),
    }
}

/// Writes a machine into the settings' list of hosts. A name already there is
/// refused rather than written over: it is how every folder on that machine
/// finds it, and its password is filed under it
pub fn add_host(spec: &HostSpec) -> Result<()> {
    add_host_at(&config_file_path(), spec)
}

pub fn add_host_at(path: &Path, spec: &HostSpec) -> Result<()> {
    let name = spec.name.trim();
    if name.is_empty() || name.contains('/') {
        anyhow::bail!(crate::i18n::t("err.host.name"));
    }
    if endpoint_of(&[spec.at.trim().to_string()], "ssh").is_none() {
        anyhow::bail!(crate::i18n::tp("err.host.address", &[("at", &spec.at)]));
    }
    let text = std::fs::read_to_string(path).unwrap_or_else(|_| "{}".into());
    let mut root: serde_json::Value = serde_json::from_str(without_bom(&text))
        .with_context(|| crate::i18n::tp("err.config.json_invalid", &[("path", &path.display().to_string())]))?;
    if !root.get("hosts").is_some_and(|h| h.is_array()) {
        root["hosts"] = serde_json::json!([]);
    }
    let hosts = root["hosts"].as_array_mut().expect("made just above");
    if hosts.iter().any(|h| h.get("name").and_then(|n| n.as_str()).is_some_and(|n| n.trim().eq_ignore_ascii_case(name))) {
        anyhow::bail!(crate::i18n::tp("err.host.taken", &[("name", name)]));
    }
    let mut clean = spec.clone();
    clean.name = name.to_string();
    clean.at = spec.at.trim().to_string();
    clean.key = spec.key.as_deref().map(str::trim).filter(|k| !k.is_empty()).map(str::to_string);
    hosts.push(serde_json::to_value(&clean)?);
    crate::crypto::write_atomic(path, &serde_json::to_string_pretty(&root)?)?;
    Ok(())
}

/// What the project `key` -- its uid, or the name it is to have -- is called
/// now on the desk `desk` (its uid, or its name). A uid no project of the desk
/// answers to is a project renamed into nothing or taken away
fn project_name_in(path: &Path, desk: &str, key: &str) -> Result<String> {
    if !is_tab_uid(key) {
        return Ok(key.to_string());
    }
    let text = std::fs::read_to_string(path).unwrap_or_else(|_| "{}".into());
    let mut doc: serde_json::Value = serde_json::from_str(without_bom(&text))
        .with_context(|| crate::i18n::tp("err.config.json_invalid", &[("path", &path.display().to_string())]))?;
    // A desk or project copied by hand is told from the one it copies, as reading tells it
    settle_doc_copies(&mut doc);
    let entry = doc
        .get("desks")
        .and_then(|d| d.as_array())
        .and_then(|list| list.iter().find(|w| desk_is(w, desk)))
        .and_then(|w| w.as_object());
    let scope = entry.map(entry_scope).unwrap_or_default();
    entry
        .and_then(|w| w.get("projects"))
        .and_then(|p| p.as_array())
        .and_then(|list| list.iter().find(|p| project_is(p, &scope, key)))
        .and_then(|p| p.get("name").and_then(|n| n.as_str()))
        .map(str::to_string)
        .ok_or_else(|| anyhow::anyhow!(crate::i18n::t("err.project.gone")))
}

/// What a desk entry's projects work out their uids under, when one has none
/// written: the desk as written ([`desk_scope`])
fn entry_scope(entry: &serde_json::Map<String, serde_json::Value>) -> String {
    let text = |k: &str| entry.get(k).and_then(|v| v.as_str());
    desk_scope(text("id"), text("name"))
}

/// Whether the project entry `p`, on a desk written as `scope`, is the
/// project `key` names: by who it is when `key` is a uid -- what work that
/// runs a while holds, since a project can be renamed under it -- and by its
/// name otherwise (a project being written down now, by the name it is to
/// have)
pub(crate) fn project_is(p: &serde_json::Value, scope: &str, key: &str) -> bool {
    let name = p.get("name").and_then(|n| n.as_str());
    if is_tab_uid(key) {
        let written = p.get("uid").and_then(|u| u.as_str()).map(str::trim).filter(|u| !u.is_empty());
        return match written {
            Some(u) => u == key,
            None => derived_project_uid(scope, name.unwrap_or_default()) == key,
        };
    }
    name == Some(key)
}

/// Edit one project without reserializing the typed config (unknown fields
/// belong to the person too). `create_at` permits creating a named project;
/// a uid that disappeared is never resurrected. None edits existing entries only.
fn with_project(
    path: &Path, desk: &str, project: &str, create_at: Option<&str>,
    edit: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>) -> Result<()>,
) -> Result<()> {
    let invalid = || anyhow::anyhow!(crate::i18n::tp("err.config.json_invalid", &[("path", &path.display().to_string())]));
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "{}".into(),
        Err(e) => return Err(e.into()),
    };
    let mut doc: serde_json::Value = serde_json::from_str(without_bom(&text)).map_err(|_| invalid())?;
    let Some(entry) = desk_entry_mut(&mut doc, desk) else {
        if create_at.is_none() { return Ok(()); }
        anyhow::bail!(crate::i18n::tp("err.desk.missing", &[("name", desk)]));
    };
    let scope = entry_scope(entry);
    if create_at.is_some() {
        entry.entry("projects").or_insert_with(|| serde_json::json!([]));
    }
    let Some(projects) = entry.get_mut("projects").and_then(|p| p.as_array_mut()) else {
        if create_at.is_none() { return Ok(()); }
        return Err(invalid());
    };
    let at = match projects.iter().position(|p| project_is(p, &scope, project)) {
        Some(at) => at,
        None => {
            let Some(here) = create_at else { return Ok(()); };
            if is_tab_uid(project) { anyhow::bail!(crate::i18n::t("err.project.gone")); }
            let mut fresh = serde_json::json!({"name": project, "uid": new_tab_uid()});
            if !here.trim().is_empty() { fresh["at"] = serde_json::json!(here.trim()); }
            projects.push(fresh);
            projects.len() - 1
        }
    };
    let p = projects[at].as_object_mut().ok_or_else(invalid)?;
    edit(p)?;
    crate::crypto::write_atomic(path, &serde_json::to_string_pretty(&doc)?)?;
    Ok(())
}

/// Writes where a project is checked out on another machine, as that
/// project's own: the checkout its worktrees there are cut from. A project not
/// written down yet is written down with it, and one that already has a
/// checkout on that machine has it replaced -- one machine, one checkout
pub fn set_project_home(desk_id: &str, project: &str, home: &ProjectHome, here: Option<&str>) -> Result<()> {
    set_project_home_at(&config_file_path(), desk_id, project, home, here)
}

/// The same, told which settings file to edit. `here` is the project's
/// checkout on this PC, written with a project written down now for the first
/// time -- a project worked out from its checkout would otherwise lose it
pub fn set_project_home_at(path: &Path, desk_id: &str, project: &str, home: &ProjectHome, here: Option<&str>) -> Result<()> {
    with_project(path, desk_id, project, Some(here.unwrap_or_default()), |p| {
        let homes = p.entry("homes").or_insert_with(|| serde_json::json!([]))
            .as_array_mut().ok_or_else(|| anyhow::anyhow!(crate::i18n::tp("err.config.json_invalid", &[("path", &path.display().to_string())])))?;
        let written = serde_json::to_value(home)?;
        match homes.iter().position(|h| h.get("host").and_then(|n| n.as_str()) == Some(home.host.as_str())) {
            Some(i) => homes[i] = written,
            None => homes.push(written),
        }
        Ok(())
    })
}

/// Takes a project's checkout on a machine off the project: the checkout is
/// gone, and the next worktree there makes a new one (on a MicroVM) or asks
/// where one is (on a server)
pub fn drop_project_home(desk_id: &str, project: &str, host: &str) -> Result<()> {
    with_project(&config_file_path(), desk_id, project, None, |p| {
        if let Some(homes) = p.get_mut("homes").and_then(|h| h.as_array_mut()) {
            homes.retain(|h| h.get("host").and_then(|n| n.as_str()) != Some(host));
            if homes.is_empty() { p.shift_remove("homes"); }
        }
        Ok(())
    })
}

/// Writes the git account a project signs in with, as the project's own: a
/// project written down by name, with no folder on this PC to find it by
pub fn set_project_git_account(desk_id: &str, project: &str, account: &str) -> Result<()> {
    set_project_value(desk_id, project, "git_account", Some(account))
}

/// Writes a yes-or-no setting of a project's, by name: no takes it off, as
/// a setting that is absent says no
pub fn set_project_flag(desk_id: &str, project: &str, key: &str, on: bool) -> Result<()> {
    set_project_property(desk_id, project, key, on.then_some(serde_json::Value::Bool(true)))
}

/// Writes one of a project's own settings, by name, onto a project written
/// down by name: `None` takes it off
pub fn set_project_value(desk_id: &str, project: &str, key: &str, value: Option<&str>) -> Result<()> {
    set_project_property(desk_id, project, key, value.map(|v| serde_json::Value::String(v.into())))
}

/// Writes one of a project's git settings (see [`GitSpec`]), by name: `None`
/// takes it off, and git settings left with nothing in them go too
pub fn set_project_git_value(desk_id: &str, project: &str, key: &str, value: Option<serde_json::Value>) -> Result<()> {
    with_project(&config_file_path(), desk_id, project, None, |p| {
        let mut git = p.get("git").and_then(|g| g.as_object()).cloned().unwrap_or_default();
        match value {
            Some(v) => { git.insert(key.into(), v); }
            None => { git.shift_remove(key); }
        }
        if git.is_empty() {
            p.shift_remove("git");
        } else {
            p.insert("git".into(), serde_json::Value::Object(git));
        }
        Ok(())
    })
}

fn set_project_property(desk: &str, project: &str, key: &str, value: Option<serde_json::Value>) -> Result<()> {
    with_project(&config_file_path(), desk, project, None, |p| {
        match value {
            Some(v) => { p.insert(key.into(), v); }
            None => { p.shift_remove(key); }
        }
        Ok(())
    })
}

/// What a folder on another machine says about itself beyond where it is:
/// which project it is a piece of, and -- on a MicroVM -- which of the
/// entry's machines it is on. Written onto the folder that is at `cwd` on
/// `host`, which is then put beside the other folders of the same project on
/// the same machine, since the list is drawn in the order it is written in
pub fn set_folder_far(desk_name: &str, cwd: &Path, host: &str, project: Option<&str>, sandbox: Option<&str>) -> Result<()> {
    set_folder_far_at(&config_file_path(), desk_name, cwd, host, project, sandbox)
}

/// The same, told which settings file to edit
pub fn set_folder_far_at(
    path: &Path,
    desk_name: &str,
    cwd: &Path,
    host: &str,
    project: Option<&str>,
    sandbox: Option<&str>,
) -> Result<()> {
    let want = cwd.to_string_lossy().trim_end_matches('/').to_string();
    let on = |g: &serde_json::Value| g.get("host").and_then(|h| h.as_str()) == Some(host);
    // A folder names its project by the name it has now: what was handed in
    // may be who it is, held by work that started before it was renamed
    let named = match project.map(str::trim).filter(|p| !p.is_empty()) {
        Some(key) => Some(project_name_in(path, desk_name, key)?),
        None => None,
    };
    let project = named.as_deref();
    with_folders(path, desk_name, |folders| {
        let Some(at) = folders.iter().position(|g| {
            on(g) && g.get("cwd").and_then(|c| c.as_str()).is_some_and(|c| c.trim_end_matches('/') == want)
        }) else {
            return Ok(());
        };
        let mut folder = folders.remove(at);
        if let Some(p) = project.map(str::trim).filter(|p| !p.is_empty()) {
            folder["project"] = serde_json::json!(p);
        }
        if let Some(s) = sandbox.map(str::trim).filter(|s| !s.is_empty()) {
            folder["sandbox"] = serde_json::json!(s);
        }
        let kin = |g: &serde_json::Value| {
            on(g) && project.is_some() && g.get("project").and_then(|p| p.as_str()) == project
        };
        match folders.iter().rposition(kin) {
            Some(last) => folders.insert(last + 1, folder),
            None => folders.insert(at, folder),
        }
        Ok(())
    })
}

/// Where a tab's terminal is, when it is not on this machine.
///
/// Written the way the world writes it -- `ssh://deploy@example.com:22` -- and
/// told apart by the head of the command, the same way a browser and a docker
/// tab are. A command that merely *starts with* the word `ssh` is not this:
/// that is `ssh.exe`, a program like any other, and it keeps working exactly
/// as it did. This is the app's own connection (see [`crate::ssh`]), which is
/// what lets a stored password be sent without anybody typing it.
///
/// Nothing here is a secret: a host and a user are the address on an envelope.
/// What the password is called is worked out from the desk and the tab,
/// by whoever is launching, so that it is not something to write down twice
pub fn ssh_endpoint(argv: &[String]) -> Option<(String, u16, String)> {
    endpoint_of(argv, "ssh")
}

/// The same, for a file panel: `sftp://deploy@example.com:22`.
///
/// A panel carries its own address rather than borrowing another tab's. It was
/// the other way round for one afternoon and it was a maze: a person adding a
/// file panel found a list with nothing in it and no way to say what they
/// wanted, because the thing to fill in was on a tab they had not made yet.
/// The settings for a tab are on that tab.
///
/// Nothing is lost by it. Two tabs written to the same address share one
/// connection anyway -- [`crate::ssh::Spec::route`] is what a live connection
/// is filed under -- so a terminal and its files still travel together without
/// anybody having to say so
pub fn sftp_endpoint(argv: &[String]) -> Option<(String, u16, String)> {
    endpoint_of(argv, "sftp")
}

/// Whether this tab is the file panel at all, filled in or not.
///
/// A half-written address is still a panel: the tab has to hold its place on
/// the screen and say what it needs, rather than being handed to the launcher
/// as the name of a program
pub fn is_sftp_panel(argv: &[String]) -> bool {
    argv.first().is_some_and(|h| {
        h.len() >= 7 && h[..7].eq_ignore_ascii_case("sftp://")
    })
}

fn endpoint_of(argv: &[String], scheme: &str) -> Option<(String, u16, String)> {
    let head = argv.first()?;
    let mark = format!("{scheme}://");
    if head.len() < mark.len() || !head[..mark.len()].eq_ignore_ascii_case(&mark) {
        return None;
    }
    let rest = &head[mark.len()..];
    let (user, hostport) = rest.split_once('@')?;
    if user.trim().is_empty() {
        return None;
    }
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) => (h, p.parse().ok()?),
        None => (hostport, 22u16),
    };
    let host = host.trim_matches(['[', ']']).trim_end_matches('/');
    if host.is_empty() {
        return None;
    }
    Some((host.to_string(), port, user.to_string()))
}

/// Whether this tab is a browser. Returns the URL if so.
///
/// Told apart the same way as ssh/docker/wsl: by the head of the command string.
/// The settings screen's "type" field follows this same rule
pub fn browser_url_of(argv: &[String]) -> Option<String> {
    let (head, rest) = argv.split_first()?;
    if !head.eq_ignore_ascii_case("browser") && !head.eq_ignore_ascii_case("web") {
        return None;
    }
    // Everything after the word: a web address has no spaces, but the path of
    // a file on this PC may (`browser D:/my site/index.html`)
    let url = rest.join(" ").trim().to_string();
    (!url.is_empty()).then_some(url)
}

/// What git does for one project: the branches a commit refuses to land on,
/// and what the AI is told when it writes for the repository.
///
/// A project's, because these are a team's rules, and a team is a repository:
/// one desk holds a client's repository beside the person's own, and the two
/// spell their commits differently. Kept on the desk, one prompt served both
/// and one of them was always wrong.
///
/// Two levels. `message_prompt` is the whole of what the AI is told -- there
/// is no instruction kept out of sight behind it. `{diff}` in it is where the
/// change goes (after it, when it is not written), `{ai}` becomes the name
/// of the AI answering and `{language}` the language the screen is in. For
/// more than words, `message_lua` replaces the template that asks, and can
/// reach anything automation can reach.
#[derive(Debug, Clone, Default, Deserialize, serde::Serialize, PartialEq, Eq)]
pub struct GitSpec {
    /// The whole prompt. Absent is the default prompt; empty is no instruction
    /// at all, the change alone
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_prompt: Option<String>,
    /// Written by earlier versions: an instruction added to a prompt that was
    /// not shown. Read as the default prompt with it on the end, which is
    /// what those versions asked, until the prompt is written out whole
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_hint: Option<String>,
    /// The whole prompt a pull request's title and description are asked with,
    /// in the same three states as `message_prompt`. Its words to fill in are
    /// `{branch}`, `{base}`, `{commits}`, `{diff}` and `{ai}`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr_prompt: Option<String>,
    /// The prompt an issue is drafted from somebody's notes with, in the same
    /// three states. Its words to fill in are `{text}` and `{ai}`; the shape of
    /// the answer is always added after it (see `hooks::ISSUE_DRAFT_LUA`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue_prompt: Option<String>,
    /// What an AI tab opened to finish a stopped merge is told first, in the same
    /// three states. Its words to fill in are `{folder}`, `{branch}`, `{base}`
    /// and `{files}`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_prompt: Option<String>,
    /// What an AI tab opened to fix a failed CI run is told first, in the same
    /// three states. Its words to fill in are `{pr}`, `{title}`, `{url}`,
    /// `{branch}`, `{folder}`, `{checks}` and `{language}`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ci_prompt: Option<String>,
    /// What an AI tab opened to answer a pull request's review is told first,
    /// in the same three states. Its words to fill in are `{pr}`, `{title}`,
    /// `{url}`, `{branch}`, `{folder}`, `{comments}` and `{language}`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_prompt: Option<String>,
    /// Lua that produces the message itself. When set, the built-in template is
    /// not used at all -- this is the whole of it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_lua: Option<String>,
    /// The branches the panel will not commit straight onto, for every folder
    /// that has not said otherwise. `*` stands for any run of characters.
    ///
    /// Absent means [`crate::git::DEFAULT_PROTECTED`]; an empty list means
    /// nothing is guarded, which is what one person working alone on their own
    /// repository is entitled to want
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protect: Option<Vec<String>>,
    /// Whether the desk's default destination is told when a review of one
    /// of this project's pull requests comes back, findings or none. Absent
    /// is yes, which the settings show ticked
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notify_review: Option<bool>,
    /// The same, for the checks on a pull request's newest commit ending,
    /// passed or failed
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notify_ci: Option<bool>,
    /// The GitHub Project the Issue tab shows for this project: its address
    /// on GitHub (`https://github.com/orgs/<owner>/projects/<n>`) or
    /// `owner/number`. Chosen on that tab; absent until somebody chooses one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github_project: Option<String>,
}

impl GitSpec {
    /// Whether a review that came back is told
    pub fn tells_review(&self) -> bool {
        self.notify_review != Some(false)
    }
    /// Whether checks that ended are told
    pub fn tells_ci(&self) -> bool {
        self.notify_ci != Some(false)
    }
    /// The prompt the commit message is asked with, before `{ai}` and `{diff}`
    /// are filled in: the one written, else the default -- carrying on the end
    /// an instruction an earlier version kept apart from it
    pub fn commit_prompt(&self) -> String {
        if let Some(p) = &self.message_prompt {
            return p.clone();
        }
        let base = crate::i18n::t("ai.commit.default_prompt");
        match self.message_hint.as_deref().map(str::trim).filter(|h| !h.is_empty()) {
            Some(h) => format!("{base}\n\n{h}"),
            None => base,
        }
    }
    /// The prompt a pull request is drafted with: the one written, else the default
    pub fn pr_prompt(&self) -> String {
        self.pr_prompt.clone().unwrap_or_else(|| crate::i18n::t("ai.pr.default_prompt"))
    }
    /// What an AI tab opened to finish a stopped merge is told: the one written,
    /// else the default
    pub fn merge_prompt(&self) -> String {
        self.merge_prompt.clone().unwrap_or_else(|| crate::i18n::t("ai.merge.default_prompt"))
    }
    /// What an AI tab opened to fix a failed CI run is told: the one written,
    /// else the default
    pub fn ci_prompt(&self) -> String {
        self.ci_prompt.clone().unwrap_or_else(|| crate::i18n::t("ai.ci.default_prompt"))
    }
    /// What an AI tab opened to answer a pull request's review is told: the
    /// one written, else the default
    pub fn review_prompt(&self) -> String {
        self.review_prompt.clone().unwrap_or_else(|| crate::i18n::t("ai.review.default_prompt"))
    }
    /// The prompt an issue is drafted with: the one written, else the default
    pub fn issue_prompt(&self) -> String {
        self.issue_prompt.clone().unwrap_or_else(|| crate::i18n::t("ai.issue.default_prompt"))
    }
    /// The branches to guard where nobody has said anything more specific.
    pub fn protected(&self) -> Vec<String> {
        match &self.protect {
            Some(list) => list
                .iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            None => crate::git::DEFAULT_PROTECTED
                .iter()
                .map(|s| s.to_string())
                .collect(),
        }
    }
}

/// Whether this tab is the git panel.
///
/// Told apart by the head of the command, the same way browser/ssh/docker are.
/// The word on its own, with nothing after it: `git status` in a tab is
/// somebody wanting a terminal that runs git, and taking that away would be
/// rude. `git` alone in a terminal only prints its own usage, so nobody meant
/// that
pub fn is_git_panel(argv: &[String]) -> bool {
    matches!(argv, [head] if head.eq_ignore_ascii_case("git"))
}

/// Whether this tab is the editor.
///
/// Told apart the same way the git panel is: the word on its own. `editor
/// notes.txt` in a tab is somebody wanting to run a program called editor, and
/// taking that away would be rude.
pub fn is_editor_panel(argv: &[String]) -> bool {
    matches!(argv, [head] if head.eq_ignore_ascii_case("editor"))
}

/// Whether this tab is a split: a row that runs nothing and shows several
/// other rows at once, divided.
///
/// Told apart the same way the git panel and the editor are, by the word on
/// its own: `split` with anything after it is somebody wanting to run a
/// program called split, and taking that away would be rude.
///
/// It is a row and not a mode of the board because an arrangement belongs to
/// whoever made it. Kept as a mode, one arrangement was shared by every folder
/// on a desk, so a split made in one folder was waiting in the next one with
/// nobody able to say where it came from. As a row it has a name, a place in a
/// folder, and its own ✕.
pub fn is_split_panel(argv: &[String]) -> bool {
    matches!(argv, [head] if head.eq_ignore_ascii_case("split"))
}

/// Whether this tab is drawn by the app itself rather than run as a program:
/// a page, the git panel, a file transfer, the editor or a split.
///
/// One list for every place that starts a folder's programs. Each of those
/// places once kept its own, and the editor was left out of them: a folder
/// with an editor tab tried to run a program called "editor" and told the
/// user to install it
pub fn is_app_panel(argv: &[String]) -> bool {
    browser_url_of(argv).is_some()
        || is_git_panel(argv)
        || is_sftp_panel(argv)
        || is_editor_panel(argv)
        || is_split_panel(argv)
}



impl TabConfig {
    /// Prefer automation, falling back to the old name lua
    pub fn automation_path(&self) -> Option<String> {
        self.automation.clone().or_else(|| self.lua.clone())
    }
}

impl Config {
    pub fn automation_path(&self) -> Option<String> {
        self.automation.clone().or_else(|| self.lua.clone())
    }
}

pub struct FlatTab {
    pub cfg: TabConfig,
    /// Display indent depth (0 = parent)
    pub depth: u16,
    /// Which of the desk's working folders this tab belongs to, and
    /// therefore where it starts
    pub folder: usize,
}

impl FlatTab {
    /// What a panel or a page written here is known by: its id, else its
    /// name. The runtime opens a page under this name, and automation
    /// addresses it by the same
    pub fn page_key(&self) -> String {
        self.cfg
            .id
            .clone()
            .or_else(|| self.cfg.name.clone())
            .unwrap_or_else(|| "browser".into())
    }
}

/// A 5-character stand-in for a name that has no letters of its own.
///
/// FNV-1a over the name, in base 36. Short enough to keep or to change by
/// hand. The settings screen computes the same thing in its own copy
/// (`hash5` there) so that what it offers while you type is what the app
/// settles on when it reads the file; changing one means changing both.
fn hash5(s: &str) -> String {
    let mut h: u32 = 0x811c_9dc5;
    // The screen hashes UTF-16 code units, because that is what a JavaScript
    // string is made of. Matching it is the whole point of this function
    for u in s.encode_utf16() {
        h ^= u as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    let base36 = |mut n: u32| {
        let digits = b"0123456789abcdefghijklmnopqrstuvwxyz";
        let mut out = Vec::new();
        while n > 0 {
            out.push(digits[(n % 36) as usize]);
            n /= 36;
        }
        if out.is_empty() {
            out.push(b'0');
        }
        out.reverse();
        String::from_utf8(out).expect("base-36 digits are ASCII")
    };
    let s = format!("{:0>5}", base36(h));
    s[s.len() - 5..].to_string()
}

/// The name automation would call something, inferred from the name on screen.
///
/// Latin letters and digits become a slug (`My Tab` -> `my-tab`); a name made
/// of anything else -- Japanese, say -- has no slug to give, so it stands
/// behind a short hash instead. Same rule as the settings screen's `slugId`.
pub fn slug_id(name: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut cur = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            cur.push(c);
        } else if !cur.is_empty() {
            parts.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    if !parts.is_empty() {
        let joined = parts.join("-");
        return joined.chars().take(24).collect();
    }
    match name.trim() {
        "" => String::new(),
        t => hash5(t),
    }
}

/// `base`, or the first of `base-2`, `base-3`... that nobody has taken.
/// The same walk the settings screen does, and the same one an imported
/// desk's folders take (see `deskpack::free_name`)
pub fn unique_id(base: &str, used: &std::collections::HashSet<String>) -> String {
    if base.is_empty() {
        return String::new();
    }
    if !used.contains(base) {
        return base.to_string();
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|c| !used.contains(c))
        .expect("some suffix is free sooner or later")
}

/// The words a tab with no name of its own is called by.
///
/// The short nouns of the list branch names are drawn from, and only the ones
/// that are already a name automation accepts as they stand -- lower-case
/// letters, three to six of them -- so a draw never has to be tidied into
/// something else before it can be used
pub fn pet_nouns() -> Vec<&'static str> {
    petname::Petnames::small()
        .nouns
        .iter()
        .copied()
        .filter(|w| (3..=6).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_lowercase()))
        .filter(|w| !NOT_A_TAB_NAME.contains(w))
        .collect()
}

/// Words in that list a tab should not be called. Some name a person rather
/// than an animal, some are pests nobody wants to see their work filed under,
/// and some are not animals at all
pub(crate) const NOT_A_TAB_NAME: &[&str] = &[
    "man", "kid", "stud", "lab", "dane", "boxer", "racer", "hermit", "tomcat", "chow",
    "louse", "maggot", "leech", "bedbug", "tick", "flea", "worm", "grub", "slug", "mite",
    "gnat", "weevil", "earwig", "amoeba", "insect", "mammal", "rodent", "cattle",
    "ghost", "ghoul", "alien", "troll", "goblin", "satyr", "yeti", "elf", "imp",
    "drum", "sole", "shiner", "roughy", "jennet", "glider", "guinea", "bengal", "sponge",
];

/// The words put in front of a noun to make a tab's name: the short adjectives
/// of the same list, held to the same shape as the nouns so the two together
/// still read as one name automation takes as it stands
pub fn pet_adjectives() -> Vec<&'static str> {
    petname::Petnames::small()
        .adjectives
        .iter()
        .copied()
        .filter(|w| (3..=6).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_lowercase()))
        .filter(|w| !NOT_A_TAB_ADJECTIVE.contains(w))
        .collect()
}

/// Adjectives in that list that do not describe anything when put before an
/// animal, or that read as a rank or a count rather than a name
pub(crate) const NOT_A_TAB_ADJECTIVE: &[&str] = &[
    "one", "pet", "set", "key", "pro", "top", "tops", "more", "many", "next", "main", "boss",
    "live", "star", "holy", "sacred", "divine", "chief", "master", "summary", "game", "crack",
];

/// A name for a tab that has none: an adjective and a noun from those lists,
/// `calm-otter`, that nothing in the settings answers to yet.
///
/// Drawn rather than derived, because a name derived from what is on screen is
/// a name that moves. `claude`, `claude-2`, `claude-3` are handed out in the
/// order the tabs are read, so closing the first renames the two behind it --
/// and everything that addresses a tab by name is then addressing somebody
/// else.
///
/// Two words rather than one because a name is handed back to the bag when
/// its tab closes. Who a tab is does not depend on that ([`TabConfig::uid`]),
/// but a name is also what a person wrote in a message and what an AI
/// remembers being told: with a few hundred names, the next tab to draw a
/// closed tab's name was a matter of weeks, and `<@tiger>` written last week
/// reached whichever tab was `tiger` now. Tens of thousands of pairs make that
/// a thing that does not happen.
///
/// Draws again while the pair is taken, and falls back to the numbered walk
/// when nearly everything is
pub fn pet_id(used: &std::collections::HashSet<String>) -> String {
    let (adjectives, nouns) = (pet_adjectives(), pet_nouns());
    let pick = |bag: &[&'static str]| -> Option<&'static str> {
        let byte = crate::random_bytes(2)?;
        bag.get((u16::from_le_bytes([byte[0], byte[1]]) as usize) % bag.len().max(1)).copied()
    };
    for _ in 0..40 {
        let (Some(a), Some(n)) = (pick(&adjectives), pick(&nouns)) else { break };
        let name = format!("{a}-{n}");
        if !used.contains(&name) {
            return name;
        }
    }
    let first = format!("{}-{}", adjectives.first().copied().unwrap_or("new"), nouns.first().copied().unwrap_or("tab"));
    unique_id(&first, used)
}

/// What each tab of the settings is called, by its uid: for a page that is
/// handed uids from somewhere that keeps tabs by them (a machine's terminals,
/// the calls they made while the app was away) and has to say a name
pub fn tab_names_by_uid() -> std::collections::HashMap<String, String> {
    load()
        .map(|c| c.resolve_desks().0)
        .unwrap_or_default()
        .into_iter()
        .flat_map(|d| d.tabs)
        .filter_map(|t| Some((t.cfg.uid?, t.cfg.id?)))
        .collect()
}

/// Who a desk written without a uid is: worked out from the id or name it
/// was written with, for the reasons a tab's is ([`derived_tab_uid`])
pub fn derived_desk_uid(scope: &str) -> String {
    derived_tab_uid("\0desk", scope)
}

/// Who a project written without a uid is, on the desk written as `scope`
pub fn derived_project_uid(scope: &str, name: &str) -> String {
    derived_tab_uid(&format!("\0project\0{scope}"), name)
}

/// The uid of a project as read: the one written, else the one its desk and
/// name work out to. The same answer [`Config::resolve_desks`] gives, for a
/// caller holding the entry as written
pub fn project_uid_of(scope: &str, p: &ProjectSpec) -> String {
    p.uid.as_deref().map(str::trim).filter(|u| !u.is_empty()).map(str::to_string).unwrap_or_else(|| derived_project_uid(scope, &p.name))
}

/// Who a new tab is: a random UUID, never handed to another tab
pub fn new_tab_uid() -> String {
    crate::random_uuid()
}

/// Who a tab written without a uid is, worked out from where it is written
/// (`scope`: its desk, [`desk_scope`]) and what it is called there.
///
/// Worked out rather than drawn, for two reasons. The settings are shared
/// between PCs by whatever syncs the folder, and every PC carries an old file
/// forward on its own first start: a random value would be a different one on
/// each, and the records each kept under its own would be cut loose by the
/// other's write. And a line nobody gave a uid -- written by hand, or copied
/// in by the settings screen's text editor -- is read many times before
/// anything writes it, and has to be the same tab each time it is read.
///
/// Shaped as a UUID of the name-based kind (version 5's bits), so it reads as
/// a uid and can never be one [`new_tab_uid`] drew
pub fn derived_tab_uid(scope: &str, name: &str) -> String {
    use sha2::Digest as _;
    let mut h = sha2::Sha256::new();
    h.update(b"shikisha-tab\0");
    h.update(scope.as_bytes());
    h.update(b"\0");
    h.update(name.as_bytes());
    let d = h.finalize();
    let mut b = [0u8; 16];
    b.copy_from_slice(&d[..16]);
    b[6] = (b[6] & 0x0f) | 0x50;
    b[8] = (b[8] & 0x3f) | 0x80;
    let x: String = b.iter().map(|v| format!("{v:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &x[0..8], &x[8..12], &x[12..16], &x[16..20], &x[20..32])
}

/// What a desk is called when working out the uids of its tabs: the id it
/// was written with, else its name. Read from the desk as written, so the
/// carrying-forward of a file (`migrate`) and the reading of it agree on
/// it before either has settled anything
pub fn desk_scope(id: Option<&str>, name: Option<&str>) -> String {
    let id = id.map(str::trim).unwrap_or("");
    match id.is_empty() {
        false => id.to_string(),
        true => name.map(str::trim).unwrap_or("").to_string(),
    }
}

/// Whether `uid` is one worked out from a desk and a name
/// ([`derived_tab_uid`]) rather than drawn for a new tab ([`new_tab_uid`]):
/// a tab that was in the settings when they were carried forward to uids,
/// or a line written without one since. Only such a tab can be the one a
/// record written before uids meant -- a tab made since was not there when
/// it was written, whatever it is called and wherever it works
pub fn uid_is_worked_out(uid: &str) -> bool {
    is_tab_uid(uid) && uid.as_bytes()[14] == b'5'
}

/// Whether `s` is shaped like a uid: what tells one from a name in a record
/// written before tabs had uids
pub fn is_tab_uid(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_hexdigit() && !c.is_ascii_uppercase(),
        })
}

/// Every automation name written down under this desk, folders, tabs and the
/// children of tabs alike. What a new one has to steer clear of
pub fn tab_ids_in(v: &serde_json::Value) -> std::collections::HashSet<String> {
    fn walk(v: &serde_json::Value, out: &mut std::collections::HashSet<String>) {
        match v {
            serde_json::Value::Array(list) => list.iter().for_each(|i| walk(i, out)),
            serde_json::Value::Object(obj) => {
                if let Some(id) = obj.get("id").and_then(|i| i.as_str()).map(str::trim)
                    && !id.is_empty()
                    && obj.get("command").is_some()
                {
                    out.insert(id.to_string());
                }
                for (k, child) in obj {
                    if matches!(k.as_str(), "folders" | "tabs" | "children") {
                        walk(child, out);
                    }
                }
            }
            _ => {}
        }
    }
    let mut out = std::collections::HashSet::new();
    walk(v, &mut out);
    out
}

/// Take the uid off every tab line in `v`, children and folders included: what
/// is being written is a copy, and [`name_new_tabs`] gives each its own
pub fn without_uids(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Array(list) => list.iter_mut().for_each(without_uids),
        serde_json::Value::Object(obj) => {
            obj.remove("uid");
            for (k, child) in obj.iter_mut() {
                if matches!(k.as_str(), "folders" | "tabs" | "children") {
                    without_uids(child);
                }
            }
        }
        _ => {}
    }
}

/// Give every tab written here that has no automation name one of its own,
/// and write it down.
///
/// Called where a tab is added to the settings file rather than where one is
/// read, because a name that is only worked out while reading is worked out
/// again next time -- from the order the tabs happen to be in. Written once,
/// at the moment the tab is made, it is the tab's for as long as the tab
/// exists.
///
/// `used` grows as names are handed out, so several tabs added at once cannot
/// be given the same one
pub fn name_new_tabs(v: &mut serde_json::Value, used: &mut std::collections::HashSet<String>) {
    match v {
        serde_json::Value::Array(list) => list.iter_mut().for_each(|i| name_new_tabs(i, used)),
        serde_json::Value::Object(obj) => {
            let blank = obj
                .get("id")
                .and_then(|i| i.as_str())
                .map(str::trim)
                .is_none_or(str::is_empty);
            // A tab is a line with something to run in it; a folder holding
            // tabs is not one, and has no automation name to be given
            if blank && obj.get("command").is_some() {
                let id = pet_id(used);
                used.insert(id.clone());
                obj.insert("id".into(), serde_json::Value::String(id));
            }
            // Who it is, from the moment it is made. A line arriving without
            // one is a new tab, whatever it is called: a copy has had its
            // own taken off ([`without_uids`]), a tab put back has kept its
            let no_uid = obj.get("uid").and_then(|u| u.as_str()).map(str::trim).is_none_or(str::is_empty);
            if no_uid && obj.get("command").is_some() {
                obj.insert("uid".into(), serde_json::Value::String(new_tab_uid()));
            }
            for (k, child) in obj.iter_mut() {
                if matches!(k.as_str(), "folders" | "tabs" | "children") {
                    name_new_tabs(child, used);
                }
            }
        }
        _ => {}
    }
}

/// Give every tab a name automation can say, and make sure no two are the same.
///
/// Automation addresses a tab by this name and by nothing else, so a tab
/// without one could not be reached, and two tabs sharing one would send work
/// to whichever happened to be first in the list -- silently, and differently
/// after a reorder. Both are settled here, once, on the way in: a tab with no
/// name of its own is given the one its display name suggests, and a name
/// already taken gets `-2` on the end.
///
/// Returns the names that had to be moved aside, so startup can say so. The
/// settings screen fills the same field as you type; this is for the files it
/// never touched -- hand-written settings, and desks brought in from
/// somewhere else
fn settle_tab_ids(tabs: &mut [FlatTab]) -> Vec<String> {
    let mut used: std::collections::HashSet<String> = tabs
        .iter()
        .filter_map(|t| t.cfg.id.as_deref().map(str::trim).filter(|s| !s.is_empty()))
        .map(str::to_string)
        .collect();
    let mut seen: std::collections::HashSet<String> = Default::default();
    let mut moved = Vec::new();
    for t in tabs.iter_mut() {
        let written = t.cfg.id.as_deref().map(str::trim).unwrap_or("").to_string();
        if !written.is_empty() && seen.insert(written.clone()) {
            continue;
        }
        // Either nothing was written, or this is the second tab to claim it
        let base = match written.is_empty() {
            false => written.clone(),
            true => {
                let name = t.cfg.name.clone().unwrap_or_default();
                let from = match name.trim().is_empty() {
                    false => name,
                    // No name on screen either: the command is what the tab
                    // will be called, so it is what the id comes from
                    true => t.cfg.command.argv().first().cloned().unwrap_or_default(),
                };
                match slug_id(&from).is_empty() {
                    false => slug_id(&from),
                    true => "tab".into(),
                }
            }
        };
        let id = unique_id(&base, &used);
        if !written.is_empty() {
            moved.push(written);
        }
        used.insert(id.clone());
        seen.insert(id.clone());
        t.cfg.id = Some(id);
    }
    moved.sort();
    moved.dedup();
    moved
}

/// Give every tab read without a uid the one its desk and its name work out
/// to ([`derived_tab_uid`]), and one that holds the uid of a tab before it on
/// the desk -- a line copied by hand -- the one its copy works out to
/// ([`settle_copies`]). Run after [`settle_tab_ids`], whose names are unique
/// on the desk, so what this gives is too -- and the same every time the file
/// is read, which is what lets the line go unwritten until something writes
/// it anyway
fn settle_tab_uids(tabs: &mut [FlatTab], scope: &str) {
    for t in tabs.iter_mut() {
        let written = t.cfg.uid.as_deref().map(str::trim).unwrap_or("").to_string();
        t.cfg.uid = Some(match written.is_empty() {
            true => derived_tab_uid(scope, t.cfg.id.as_deref().unwrap_or("")),
            false => written,
        });
    }
    settle_copies(tabs.iter_mut().filter_map(|t| t.cfg.uid.as_mut()), &mut Default::default());
}

/// Write down on every tab line in a settings file -- `config.json`, or a
/// desk kept in a file of its own -- the uid reading it would give the tab
/// (`migrate::to_0_24_0`). After this, a tab is who it is whatever happens to
/// its name.
///
/// The uids are the ones [`resolve_folders`] works out, taken from it rather
/// than worked out again here, so the file as written and the file as read
/// can never disagree about who a tab is. A desk whose lines cannot be read
/// is left as it is: reading it fails the same way, and this has nothing to
/// add to that.
///
/// A uid two lines hold -- one copied by hand -- is settled here too, as
/// reading settles it ([`settle_copies`]): written down, the copy keeps the
/// uid it was given whatever is moved around it later
pub fn fill_tab_uids(doc: &mut serde_json::Value) {
    fill_missing_uids(doc);
    settle_doc_copies(doc);
}

fn fill_missing_uids(doc: &mut serde_json::Value) {
    let hosts: Vec<HostSpec> = doc.get("hosts").and_then(|h| serde_json::from_value(h.clone()).ok()).unwrap_or_default();
    match doc.get_mut("desks").and_then(|d| d.as_array_mut()) {
        Some(desks) => {
            for desk in desks.iter_mut() {
                let text = |k: &str| desk.get(k).and_then(|v| v.as_str()).map(str::to_string);
                let scope = desk_scope(text("id").as_deref(), text("name").as_deref());
                // The desk itself and its projects, wherever its tabs are kept
                if desk.get("uid").and_then(|v| v.as_str()).map(str::trim).is_none_or(str::is_empty) {
                    desk["uid"] = serde_json::json!(derived_desk_uid(&scope));
                }
                for p in desk.get_mut("projects").and_then(|p| p.as_array_mut()).into_iter().flatten() {
                    let unsaid = p.get("uid").and_then(|v| v.as_str()).map(str::trim).is_none_or(str::is_empty);
                    if let (true, Some(name)) = (unsaid, p.get("name").and_then(|v| v.as_str()).map(str::to_string)) {
                        p["uid"] = serde_json::json!(derived_project_uid(&scope, &name));
                    }
                }
                // A desk kept in its own file has its tabs there, and that
                // file is carried forward on its own
                if desk.get("file").is_some() {
                    continue;
                }
                fill_holder_uids(desk, &hosts, &scope);
            }
        }
        // Settings from before desks, and a desk's own file: the tabs are
        // written at the top. A desk's own file names itself; the settings
        // never did, which is the "" they are read under
        None => {
            let name = doc.get("name").and_then(|v| v.as_str()).map(str::to_string);
            let scope = desk_scope(None, name.as_deref());
            fill_holder_uids(doc, &hosts, &scope);
        }
    }
}

/// [`fill_tab_uids`] for what holds one desk's folders and its tabs written
/// the old way, beside them
fn fill_holder_uids(holder: &mut serde_json::Value, hosts: &[HostSpec], scope: &str) {
    let read = |k: &str| -> Option<serde_json::Value> { Some(holder.get(k).cloned().unwrap_or_else(|| serde_json::json!([]))) };
    let (Some(f), Some(t)) = (read("folders"), read("tabs")) else { return };
    let (Ok(folders), Ok(legacy)) =
        (serde_json::from_value::<Vec<FolderConfig>>(f), serde_json::from_value::<Vec<TabConfig>>(t))
    else {
        return;
    };
    // Reading and writing both settle every row before hiding archived tabs.
    let (_, tabs, _) = resolve_folders(&foldered_with(&folders, &legacy), &[], hosts, scope);
    let mut uids = tabs.into_iter().map(|t| t.cfg.uid.unwrap_or_default());
    visit_tab_lines(holder, &mut |line| {
        let Some(uid) = uids.next() else { return };
        if let Some(o) = line.as_object_mut() {
            // Persist the copies resolved within this desk before the pass
            // across desks, using the same order of derivation as reading.
            if o.get("uid").and_then(|v| v.as_str()) != Some(uid.as_str()) {
                o.insert("uid".into(), serde_json::json!(uid));
            }
        }
    });
}

/// Every tab line `holder` keeps, in the order reading puts the tabs: the
/// first folder's, then the ones written beside the folders (which reading
/// puts in the first folder), then every other folder's -- each tab before
/// its children
fn visit_tab_lines(holder: &mut serde_json::Value, each: &mut dyn FnMut(&mut serde_json::Value)) {
    fn walk(list: &mut serde_json::Value, each: &mut dyn FnMut(&mut serde_json::Value)) {
        let Some(list) = list.as_array_mut() else { return };
        for line in list {
            each(line);
            if let Some(kids) = line.get_mut("children") {
                walk(kids, each);
            }
        }
    }
    let empty_folders = holder.get("folders").and_then(|f| f.as_array()).is_none_or(|f| f.is_empty());
    if !empty_folders && let Some(first) = holder.get_mut("folders").and_then(|f| f.get_mut(0)).and_then(|g| g.get_mut("tabs")) {
        walk(first, each);
    }
    if let Some(legacy) = holder.get_mut("tabs") {
        walk(legacy, each);
    }
    if let Some(rest) = holder.get_mut("folders").and_then(|f| f.as_array_mut()) {
        for g in rest.iter_mut().skip(1) {
            if let Some(list) = g.get_mut("tabs") {
                walk(list, each);
            }
        }
    }
}

/// The lines of one kind a settings file holds, in the order reading meets
/// them
type VisitLines = dyn Fn(&mut serde_json::Value, &mut dyn FnMut(&mut serde_json::Value));

/// [`settle_copies`] on the uids written in a settings file, in the order
/// reading meets them: the desks', every desk's projects', and the tabs of
/// every desk whose tabs are in it
fn settle_doc_copies(doc: &mut serde_json::Value) {
    // Read in one pass, settled, and written back in a second over the same lines
    fn settle(doc: &mut serde_json::Value, visit: &VisitLines) {
        let mut uids: Vec<String> = Vec::new();
        visit(doc, &mut |o| uids.push(o.get("uid").and_then(|v| v.as_str()).unwrap_or("").trim().to_string()));
        settle_copies(uids.iter_mut(), &mut Default::default());
        let mut next = uids.into_iter();
        visit(doc, &mut |o| {
            if let (Some(uid), Some(o)) = (next.next(), o.as_object_mut())
                && !uid.is_empty()
                && o.get("uid").and_then(|v| v.as_str()).map(str::trim) != Some(uid.as_str())
            {
                o.insert("uid".into(), serde_json::json!(uid));
            }
        });
    }
    fn desks(doc: &mut serde_json::Value) -> &mut [serde_json::Value] {
        doc.get_mut("desks").and_then(|d| d.as_array_mut()).map(|d| d.as_mut_slice()).unwrap_or_default()
    }
    if doc.get("desks").is_none_or(|d| !d.is_array()) {
        settle(doc, &|doc, each| visit_tab_lines(doc, each));
        return;
    }
    settle(doc, &|doc, each| {
        for d in desks(doc) {
            each(d);
        }
    });
    settle(doc, &|doc, each| {
        for d in desks(doc) {
            for p in d.get_mut("projects").and_then(|p| p.as_array_mut()).into_iter().flatten() {
                each(p);
            }
        }
    });
    settle(doc, &|doc, each| {
        for d in desks(doc).iter_mut().filter(|d| d.get("file").is_none()) {
            visit_tab_lines(d, each);
        }
    });
}

/// Who the `k`th copy of `uid` is. A line copied by hand is somebody new, so
/// the uid is shaped as a new one's (never taken for one that was there when
/// uids were carried forward, `uid_is_worked_out`); it is worked out from the
/// uid it copies, so every reading of the settings and every writing of them
/// gives the copy the same one, wherever it stands in the list
fn copy_uid(uid: &str, k: usize) -> String {
    let mut u = derived_tab_uid(&format!("\0copy\0{uid}"), &k.to_string()).into_bytes();
    u[14] = b'4';
    String::from_utf8(u).unwrap_or_default()
}

/// No uid twice. In order, one that repeats an earlier one is a copy, and is
/// given the uid its copy works out to ([`copy_uid`]); the first keeps its own
fn settle_copies<'a>(uids: impl Iterator<Item = &'a mut String>, seen: &mut std::collections::HashSet<String>) {
    for uid in uids.filter(|u| !u.is_empty()) {
        if seen.insert(uid.clone()) {
            continue;
        }
        let copy = (1..).map(|k| copy_uid(uid, k)).find(|c| !seen.contains(c)).unwrap_or_default();
        seen.insert(copy.clone());
        *uid = copy;
    }
}

/// What a tab of a folder on another machine runs when nothing is written:
/// the shell that opens there, which nothing is typed into
/// ([`crate::desk::far_run`])
pub const FAR_SHELL: &str = "sh";

/// Flatten children depth-first (keeps display order matching tab numbers)
fn flatten(tabs: &[TabConfig], depth: u16, folder: usize, out: &mut Vec<FlatTab>) {
    for t in tabs {
        out.push(FlatTab {
            cfg: t.clone(),
            depth,
            folder,
        });
        flatten(&t.children, depth + 1, folder, out);
    }
}

/// The folders a definition asks for, and at least one of them.
///
/// A desk with nothing written in it still has the folder everything
/// lands in, so no caller has to answer "and if it has none".
fn foldered(folders: &[FolderConfig]) -> Vec<FolderConfig> {
    let mut out = folders.to_vec();
    if out.is_empty() {
        out.push(FolderConfig::default());
    }
    out
}

/// Folders as written, plus any tabs written the old way.
///
/// The old shape put tabs beside the folders instead of inside one. Those
/// belong to the folder a person would have put them in -- the first, which is
/// the one that exists when nobody has made a second.
fn foldered_with(folders: &[FolderConfig], legacy: &[TabConfig]) -> Vec<FolderConfig> {
    let mut out = foldered(folders);
    if !legacy.is_empty() {
        out[0].tabs.extend(legacy.iter().cloned());
    }
    out
}

/// Turns written groups into ones with a real folder, and lays their tabs out
/// in one list in the order they are shown.
/// The third value is the automation names that had to be moved aside because
/// two tabs claimed the same one (see [`settle_tab_ids`])
fn resolve_folders(
    defs: &[FolderConfig],
    projects: &[ProjectSpec],
    hosts: &[HostSpec],
    scope: &str,
) -> (Vec<Folder>, Vec<FlatTab>, Vec<String>) {
    let mut folders = Vec::with_capacity(defs.len());
    let mut tabs = Vec::new();
    for (at, def) in defs.iter().enumerate() {
        let elsewhere = def.host.as_deref().is_some_and(|h| !h.trim().is_empty());
        // Relative stays relative to the settings, so that a whole folder
        // of them can be carried to another machine.
        //
        // Unless the folder is on another machine, where a path is that
        // machine's and not this one's to interpret. `/srv/api` is not an
        // absolute path on Windows, so it would be joined to a folder
        // here and the folder would then be missing -- which it is, and
        // which is beside the point
        let cwd = def.cwd.as_deref().map(str::trim).filter(|c| !c.is_empty()).map(|c| {
            let p = std::path::PathBuf::from(c);
            match p.is_absolute() || elsewhere {
                true => p,
                false => root_dir().join(p),
            }
        });
        let project = def.project.as_deref().map(str::trim).filter(|p| !p.is_empty()).map(str::to_string);
        // Settled here, once: a folder that has said what it guards, its
        // project's answer for one that has not, and the app's own for a
        // folder in no project. A folder on another machine is placed by the
        // name it wrote, never by reading a path that is not this machine's
        let protect = match &def.protect {
            Some(list) => list.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
            None => project_among(projects, project.as_deref(), cwd.as_deref().filter(|_| !elsewhere))
                .and_then(|p| p.git.as_ref())
                .map(GitSpec::protected)
                .unwrap_or_else(|| GitSpec::default().protected()),
        };
        folders.push(Folder {
            keep_first: def.keep_first,
            parked: def.parked,
            name: def.name.clone().filter(|n| !n.trim().is_empty()),
            id: def.id.clone().filter(|i| !i.trim().is_empty()),
            // Looked up once, here, so that nothing downstream has to know
            // there was a name to look up. A name nothing answers to is the
            // same as none: the folder is on this machine
            // A MicroVM's folder names which of its machines it is on
            host: def
                .host
                .as_deref()
                .map(str::trim)
                .filter(|h| !h.is_empty())
                .and_then(|h| hosts.iter().find(|x| x.name == h))
                .map(|h| h.with_instance(def.sandbox.as_deref())),
            cwd,
            source: def.source.as_ref().map(SourceSpec::read).unwrap_or_default(),
            protect,
            project,
            work_item: def.work_item.as_deref().map(str::trim).filter(|w| !w.is_empty()).map(str::to_string),
            summary: def.summary.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string),
            auto_label: def.auto_label,
            made_by: def.made_by.as_deref().map(str::trim).filter(|m| !m.is_empty()).map(str::to_string),
            drawn: def
                .source
                .as_ref()
                .and_then(|s| s.drawn.as_deref())
                .map(str::trim)
                .filter(|d| !d.is_empty())
                .map(str::to_string),
        });
        let from = tabs.len();
        flatten(&def.tabs, 0, at, &mut tabs);
        // A tab of a folder on another machine with nothing written runs that
        // machine's shell. What such a tab is told is what is typed into the
        // shell that opens there, and nothing to type is the shell itself --
        // which is what the settings say of it. Settled here, where the desk
        // is read, because everything after counts a tab with no command as
        // no tab at all: two added that way were written down and never shown
        if folders.last().is_some_and(|f| f.host.is_some()) {
            for t in &mut tabs[from..] {
                if t.cfg.command.argv().is_empty() {
                    t.cfg.command = CommandSpec::Line(FAR_SHELL.to_string());
                }
            }
        }
    }
    // Every tab in the desk at once: automation reaches across folders,
    // so two folders holding a "reviewer" each is the same collision as two in one
    let moved = settle_tab_ids(&mut tabs);
    settle_tab_uids(&mut tabs, scope);
    // Hiding archived tabs comes after the pass across desks too.
    (folders, tabs, moved)
}

/// A name with the spaces taken off, or nothing when that leaves nothing.
fn one_name(s: &str) -> Option<String> {
    let t = s.trim().to_string();
    (!t.is_empty()).then_some(t)
}

/// A byte-order mark is not JSON.
///
/// Windows puts one there without being asked — Notepad's "UTF-8" and
/// PowerShell's `Set-Content -Encoding utf8` both write it — and the parser
/// then refuses the whole file at "line 1 column 1". For `config.json` that is
/// worse than an error: loading moves on to the next candidate, so the app
/// comes up with settings from somewhere else entirely and the edit the person
/// just made appears to have done nothing.
pub fn without_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

/// Which key does what.
///
/// Named by the action rather than by the key, because that is the question a
/// person actually has: not "what does Ctrl+B % do" but "what do I press to
/// split the screen". The list of names lives in `keys.rs` with the actions
/// themselves; nothing about them is repeated here.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct KeyBinds {
    /// The key pressed before the others. `ctrl+b` unless said otherwise
    #[serde(default)]
    pub prefix: Option<String>,
    /// Action name to key. A bare character means "after the prefix"; anything
    /// with a modifier stands on its own; `off` gives the key back
    #[serde(default, flatten)]
    pub binds: std::collections::HashMap<String, String>,
}

/// The look of the terminal: what it is written in, how big, and in what
/// colours.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct Appearance {
    /// The font stack, as CSS writes it. Empty = the built-in one, chosen for
    /// drawing box characters and Japanese in one cell each
    #[serde(default)]
    pub font: Option<String>,
    /// Point size. Changed at any time with Ctrl+wheel, and kept here
    #[serde(default)]
    pub font_size: Option<u8>,
    /// The colour scheme. Either the name of one -- from the schemes this
    /// machine already has, or the ones built in -- or a scheme written out
    /// here in the shape they are published in
    #[serde(default)]
    pub theme: Option<serde_json::Value>,
}

impl Appearance {
    /// The font stack for the page, already quoted as CSS wants it
    pub fn font_css(&self) -> String {
        match self.font.as_deref().map(str::trim).filter(|f| !f.is_empty()) {
            // Written by a person, so it may be one name or a whole stack.
            // A bare name is quoted; a stack is passed through as written
            Some(f) if f.contains(',') || f.contains('"') => f.to_string(),
            Some(f) => format!("\"{f}\", monospace"),
            None => {
                // Fonts that draw box-drawing characters and symbols in one
                // cell, Windows' first and then a Mac's (ui-monospace is SF
                // Mono, which a page cannot name). Japanese falls back to the
                // monospaced MS Gothic (Meiryo is not monospaced), and on a Mac
                // to Osaka's monospaced cut
                "\"Cascadia Mono\",\"Consolas\",ui-monospace,\"Menlo\",\"MS Gothic\",\"MS ゴシック\",\"Osaka-Mono\",monospace".into()
            }
        }
    }

    pub fn size_px(&self) -> u8 {
        self.font_size.unwrap_or(14).clamp(8, 32)
    }

    /// The colours to draw with.
    pub fn scheme(&self) -> crate::theme::Scheme {
        crate::theme::resolve(self.theme.as_ref())
    }
}

fn read_json<T: serde::de::DeserializeOwned>(path: &std::path::Path) -> Result<T> {
    let text = std::fs::read_to_string(path).with_context(|| {
        crate::i18n::tp(
            "err.config.read_failed",
            &[("path", &path.display().to_string())],
        )
    })?;
    serde_json::from_str(without_bom(&text)).with_context(|| {
        crate::i18n::tp(
            "err.config.json_invalid",
            &[("path", &path.display().to_string())],
        )
    })
}

/// Remembers the colour chosen for a project.
///
/// Against the folder git shares between the branches of one repository, so
/// every branch changes together -- the colour says "these are one project",
/// and a branch with its own would be saying the opposite. An empty colour
/// forgets the choice and hands the project back to the one worked out from
/// its name.
pub fn set_folder_color(family: &Path, color: &str) -> Result<()> {
    let path = config_file_path();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| "{}".into());
    let mut root: serde_json::Value =
        serde_json::from_str(without_bom(&text)).unwrap_or_else(|_| serde_json::json!({}));
    if !root.get("folder_colors").map(|c| c.is_object()).unwrap_or(false) {
        root["folder_colors"] = serde_json::json!({});
    }
    let key = family.display().to_string();
    let map = root["folder_colors"].as_object_mut().expect("made just above");
    match color.trim() {
        "" => {
            map.shift_remove(&key);
        }
        c => {
            map.insert(key, serde_json::json!(c));
        }
    }
    crate::crypto::write_atomic(&path, &serde_json::to_string_pretty(&root)?)?;
    Ok(())
}

/// Adds a folder to a desk's settings, with the same tabs as another.
///
/// This is what "work on another branch too" writes down. It edits the file
/// the person owns rather than keeping a second list of its own, so what
/// happened is visible in the settings screen afterwards and survives a
/// restart without anything else having to remember it.
///
/// Everything already in the file is left exactly as it was -- it is read as
/// values, not as our own types, so a key this version has never heard of
/// still comes out the other side.
pub fn append_folder(desk_name: &str, like: Option<&Path>, cwd: &Path, name: Option<&str>) -> Result<()> {
    append_folder_at(&config_file_path(), desk_name, like, cwd, name, &Start::Same, None)
}

/// The same, saying what the new folder runs, and which machine it is on
/// (`None` is this one). For a folder on another machine `like` is the folder
/// here it was cut from, which is only used to put it beside its family.
pub fn append_folder_starting(
    desk_name: &str,
    like: Option<&Path>,
    cwd: &Path,
    name: Option<&str>,
    start: &Start,
    host: Option<&str>,
) -> Result<()> {
    append_folder_at(&config_file_path(), desk_name, like, cwd, name, start, host)
}

/// The shell a terminal on this machine opens with when nothing else is
/// said, as (the name shown, the command). PowerShell on Windows. Elsewhere
/// the person's own shell, the one `$SHELL` names (zsh on a Mac unless they
/// changed it), and the system's own when that is not set
pub fn machine_shell() -> (String, String) {
    if cfg!(windows) {
        return ("PowerShell".into(), "powershell.exe".into());
    }
    let command = std::env::var("SHELL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| if cfg!(target_os = "macos") { "/bin/zsh" } else { "/bin/sh" }.into());
    let name = command.rsplit('/').next().unwrap_or(&command).to_string();
    (name, command)
}

/// The tab a folder opens with when nothing else is said: the shell chosen
/// under Basic > Default command. Git Bash is looked for where Git for Windows
/// puts it; a PC without it gets PowerShell rather than a tab that cannot start.
/// The choices are Windows' own; elsewhere it is this machine's shell
pub fn default_shell_start(which: Option<&str>) -> Start {
    let powershell = || {
        let (name, command) = machine_shell();
        Start::One { name, command }
    };
    if !cfg!(windows) {
        return powershell();
    }
    match which.map(str::trim).unwrap_or_default() {
        "cmd" => Start::One { name: crate::i18n::t("shell.cmd"), command: "cmd.exe".into() },
        "gitbash" => match git_bash_command() {
            Some(command) => Start::One { name: "Git Bash".into(), command },
            None => powershell(),
        },
        _ => powershell(),
    }
}

/// The line a tab runs to open Git Bash, the way its own shortcut opens it:
/// a login shell, so the profile Git for Windows sets up is read. None where
/// there is no Git Bash (and on any system but Windows)
pub fn git_bash_command() -> Option<String> {
    if !cfg!(windows) {
        return None;
    }
    git_bash().map(|bash| format!("\"{}\" --login -i", bash.display()))
}

/// Git for Windows' bash: beside the git on PATH (\<Git>\cmd\git.exe has
/// \<Git>\bin\bash.exe), else where its installer puts it
pub fn git_bash() -> Option<std::path::PathBuf> {
    let beside_git = std::env::var_os("PATH").into_iter().flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .filter(|d| d.join("git.exe").is_file())
        .filter_map(|d| d.parent().map(|g| g.join("bin").join("bash.exe")));
    let installed = ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"].iter()
        .filter_map(std::env::var_os)
        .map(|p| std::path::PathBuf::from(p).join("Git").join("bin").join("bash.exe"))
        .chain(std::env::var_os("LOCALAPPDATA").map(|p| std::path::PathBuf::from(p).join("Programs").join("Git").join("bin").join("bash.exe")));
    beside_git.chain(installed).find(|b| b.is_file())
}

/// A command as it is written into a tab: one line, or -- when its program is
/// quoted because its path has spaces in it -- the program and its arguments
/// apart, since a line is split at every space when it is read back
/// The line of the one tab an ask named: its name only when it has one, so
/// the tab is called what its command makes it otherwise (`TabConfig::name`)
fn one_tab(name: &str, command: &str) -> serde_json::Value {
    let mut tab = serde_json::json!({ "command": command_value(command) });
    if !name.trim().is_empty() {
        tab["name"] = serde_json::json!(name.trim());
    }
    tab
}

pub fn command_value(command: &str) -> serde_json::Value {
    let c = command.trim();
    match c.strip_prefix('"').and_then(|rest| rest.split_once('"')) {
        Some((program, args)) => {
            let mut argv = vec![program.to_string()];
            argv.extend(args.split_whitespace().map(str::to_string));
            serde_json::json!(argv)
        }
        None => serde_json::json!(c),
    }
}

/// What a folder just made should run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    /// The same tabs as the folder it was cut from: same faces, new branch
    Same,
    /// The same tabs as the folder at this path on the machine the new one is
    /// on. What a worktree on a server takes from the server's checkout: the
    /// folder the ask came from is here, and its tabs are this PC's
    SameAs(std::path::PathBuf),
    /// Nothing. The folder is there, with a + to press
    Nothing,
    /// One tab, running this. `name` is what the tab is called
    One { name: String, command: String },
}

/// A path on another machine written the one way: its slashes, no slash at
/// the end. Compared as text, since this machine cannot ask that one
fn far_spelling(p: &str) -> String {
    p.trim().replace('\\', "/").trim_end_matches('/').to_string()
}

/// The same, told which settings file to edit. Split out so it can be checked
/// against a file of its own rather than against whatever this machine has
pub fn append_folder_at(
    path: &Path,
    desk_name: &str,
    like: Option<&Path>,
    cwd: &Path,
    name: Option<&str>,
    start: &Start,
    host: Option<&str>,
) -> Result<()> {
    let host = host.map(str::trim).filter(|h| !h.is_empty());
    with_folders(path, desk_name, |folders| {
        // The tabs to bring along: whoever is already working in the folder
        // this was asked for from. Same faces, new branch -- unless the ask
        // said what should run instead
        let tabs = match (host, start) {
            (_, Start::Nothing) => serde_json::json!([]),
            // Every tab in a folder on another machine is a terminal on that
            // machine. Copying the faces from here would put an AI's name on
            // a plain shell, so it gets one tab: the one the ask named, which
            // is the AI the project's machines are given (typed into the
            // terminal there once it is open, see `TabOptions::remote_run`)
            (Some(_), Start::One { name, command }) => serde_json::json!([one_tab(name, command)]),
            // The tabs of the checkout on that machine it was cut from, the way
            // a worktree here takes its checkout's -- they are already that
            // machine's terminals
            (Some(h), Start::SameAs(at)) => folders
                .iter()
                .find(|g| {
                    g.get("host").and_then(|x| x.as_str()).map(str::trim) == Some(h)
                        && g.get("cwd").and_then(|c| c.as_str()).map(far_spelling) == Some(far_spelling(&at.to_string_lossy()))
                })
                .and_then(|g| g.get("tabs").cloned())
                .filter(|t| t.as_array().is_some_and(|a| !a.is_empty()))
                .unwrap_or_else(|| serde_json::json!([{ "name": h, "command": FAR_SHELL }])),
            // Or, when nothing was named, a terminal named for the machine
            (Some(h), Start::Same) => serde_json::json!([{ "name": h, "command": FAR_SHELL }]),
            (None, Start::SameAs(at)) => folders
                .iter()
                .find(|g| g.get("cwd").and_then(|c| c.as_str()).map(resolve_folder_cwd).is_some_and(|c| c == *at))
                .and_then(|g| g.get("tabs").cloned())
                .unwrap_or_else(|| serde_json::json!([])),
            (None, Start::Same) => like
                .and_then(|want| {
                    folders.iter().find(|g| {
                        g.get("cwd")
                            .and_then(|c| c.as_str())
                            .map(resolve_folder_cwd)
                            .is_some_and(|c| c == want)
                    })
                })
                .and_then(|g| g.get("tabs").cloned())
                .unwrap_or_else(|| serde_json::json!([])),
            (None, Start::One { name, command }) => serde_json::json!([one_tab(name, command)]),
        };
        // What marks the copies apart. The branch when there is one, since two
        // branches can end in the same word (`feature/login`, `fix/login`) and
        // their folders would then hand out the same name twice
        let mark = name
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(|n| n.replace('/', "-"))
            .or_else(|| cwd.file_name().map(|n| n.to_string_lossy().to_string()))
            .unwrap_or_default();
        let mut folder =
            serde_json::json!({ "cwd": cwd.display().to_string(), "tabs": retag(tabs, &mark) });
        // A copy whose original had no automation name would have none either,
        // and a name worked out while reading is worked out from the order the
        // tabs are in -- so this folder's tabs would be renamed by somebody
        // closing a tab in another folder. Named here, once, against the whole
        // desk: the copies came from a folder that is still in it
        let mut used: std::collections::HashSet<String> =
            folders.iter().flat_map(tab_ids_in).collect();
        name_new_tabs(&mut folder, &mut used);
        if let Some(n) = name.map(str::trim).filter(|n| !n.is_empty()) {
            folder["name"] = serde_json::json!(n);
        }
        // The machine it is on. Without it the folder reads as one on this
        // machine: its tabs would start here, in a path that only exists there
        if let Some(h) = host {
            folder["host"] = serde_json::json!(h);
        }
        // What it would take to make this folder again, written now rather than
        // asked for later. Nobody remembers which branch a folder held six
        // weeks ago, and the label above cannot be turned back into one -- it
        // flattens `work/2` and `work-2` to the same word. Only here: a folder
        // on another machine is never made again from this one
        if let (None, Some(branch), Some(from)) = (host, name, like)
            && let Some(url) = crate::repo::remote_url_of(from) {
                folder["source"] = serde_json::to_value(SourceSpec::worktree(
                    &crate::folders::scrub(&url),
                    branch,
                    &crate::worktree::default_base(from),
                ))?;
            }
        // Beside the folders it belongs with. A branch of one project written
        // after an unrelated one reads as unrelated: the list is drawn in the
        // order this is written in, and a family that is not next to itself is
        // a family nobody can see. A path on another machine cannot be asked
        // about here, so there the family is the one of the folder it was cut from
        let family = match host {
            Some(_) => like.and_then(crate::repo::family_of),
            None => crate::repo::family_of(cwd),
        };
        let last_of_family = family.as_ref().and_then(|f| {
            folders.iter().rposition(|g| {
                g.get("cwd")
                    .and_then(|c| c.as_str())
                    .map(resolve_folder_cwd)
                    .and_then(|c| crate::repo::family_of(&c))
                    .as_ref()
                    == Some(f)
            })
        });
        match last_of_family {
            Some(at) => folders.insert(at + 1, folder),
            None => folders.push(folder),
        }
        Ok(())
    })
}

/// Change one saved organization flag for the whole selection atomically.
pub fn arrange_folders(desk: &str, paths: &[std::path::PathBuf], action: &str) -> Result<()> {
    arrange_folders_at(&config_file_path(), desk, paths, action)
}

pub fn arrange_folders_at(path: &Path, desk: &str, paths: &[std::path::PathBuf], action: &str) -> Result<()> {
    let (field, value) = match action {
        "pin" => ("keep_first", true),
        "unpin" => ("keep_first", false),
        "archive" => ("parked", true),
        "restore" => ("parked", false),
        _ => anyhow::bail!("{}", crate::i18n::t("err.folders.action")),
    };
    with_folders(path, desk, |folders| {
        let indices: Vec<usize> = paths.iter().map(|p| {
            folders.iter().position(|g| folder_is(g, p))
                .ok_or_else(|| anyhow::anyhow!("{}", crate::i18n::t("err.folders.changed")))
        }).collect::<Result<_>>()?;
        for index in indices {
            folders[index][field] = serde_json::json!(value);
        }
        Ok(())
    })
}

/// A person naming a folder stops its automatic naming.
pub fn rename_folder(desk_name: &str, cwd: &Path, name: &str) -> Result<()> {
    rename_folder_at(&config_file_path(), desk_name, cwd, name)
}

/// The same, told which settings file to edit.
pub fn rename_folder_at(path: &Path, desk_name: &str, cwd: &Path, name: &str) -> Result<()> {
    with_folders(path, desk_name, |folders| {
        let Some(g) = find_folder(folders, cwd) else {
            return Ok(());
        };
        let Some(o) = g.as_object_mut() else {
            return Ok(());
        };
        match name.trim() {
            "" => {
                o.shift_remove("name");
            }
            n => {
                o.insert("name".into(), serde_json::json!(n));
            }
        }
        o.shift_remove("auto_label");
        Ok(())
    })
}

/// Turns a folder's automatic name and summary on or off.
pub fn set_folder_auto_label(desk_name: &str, cwd: &Path, on: bool) -> Result<()> {
    set_folder_auto_label_at(&config_file_path(), desk_name, cwd, on)
}

/// The same, told which settings file to edit.
pub fn set_folder_auto_label_at(path: &Path, desk_name: &str, cwd: &Path, on: bool) -> Result<()> {
    with_folders(path, desk_name, |folders| {
        let Some(o) = find_folder(folders, cwd).and_then(|g| g.as_object_mut()) else {
            return Ok(());
        };
        match on {
            true => {
                o.insert("auto_label".into(), serde_json::json!(true));
            }
            false => {
                o.shift_remove("auto_label");
            }
        }
        Ok(())
    })
}

/// Writes which AI tab made a folder (see [`FolderConfig::made_by`])
pub fn set_folder_made_by(desk_name: &str, cwd: &Path, by: &str) -> Result<()> {
    set_folder_made_by_at(&config_file_path(), desk_name, cwd, by)
}

/// The same, told which settings file to edit.
pub fn set_folder_made_by_at(path: &Path, desk_name: &str, cwd: &Path, by: &str) -> Result<()> {
    with_folders(path, desk_name, |folders| {
        if let Some(o) = find_folder(folders, cwd).and_then(|g| g.as_object_mut()) {
            o.insert("made_by".into(), serde_json::json!(by));
        }
        Ok(())
    })
}

/// Writes the name and summary an AI wrote for a folder -- but only into a
/// folder that still asks for one. The AI took seconds to answer, and in that
/// time a person may have named the folder themselves, or taken it off the
/// list; either way what they did stands. Answers whether it was written
pub fn write_folder_label(desk_name: &str, cwd: &Path, name: &str, summary: &str) -> Result<bool> {
    write_folder_label_at(&config_file_path(), desk_name, cwd, name, summary)
}

/// The same, told which settings file to edit.
pub fn write_folder_label_at(
    path: &Path,
    desk_name: &str,
    cwd: &Path,
    name: &str,
    summary: &str,
) -> Result<bool> {
    let mut wrote = false;
    with_folders(path, desk_name, |folders| {
        let Some(o) = find_folder(folders, cwd).and_then(|g| g.as_object_mut()) else {
            return Ok(());
        };
        if o.get("auto_label").and_then(|v| v.as_bool()) != Some(true) {
            return Ok(());
        }
        for (key, value) in [("name", name.trim()), ("summary", summary.trim())] {
            if !value.is_empty() {
                o.insert(key.into(), serde_json::json!(value));
            }
        }
        wrote = true;
        Ok(())
    })?;
    Ok(wrote)
}

/// Writes down where a folder came from, so no machine has to ask again.
///
/// Called at the moment a folder is made, and once more for a folder that was
/// written by hand and had to be asked about. Both write the same thing, so
/// "answered once" and "made by us" leave the settings in the same state and
/// every machine after this one is silent.
pub fn set_folder_source(desk_name: &str, cwd: &Path, source: &SourceSpec) -> Result<()> {
    set_folder_source_at(&config_file_path(), desk_name, cwd, source)
}

/// The same, told which settings file to edit.
pub fn set_folder_source_at(
    path: &Path,
    desk_name: &str,
    cwd: &Path,
    source: &SourceSpec,
) -> Result<()> {
    with_folders(path, desk_name, |folders| {
        let Some(g) = find_folder(folders, cwd) else {
            return Ok(());
        };
        g["source"] = serde_json::to_value(source)?;
        Ok(())
    })
}

/// The branch a folder is on, written where it was already written down, and
/// whether this app is the one that thought of the name.
///
/// Two facts and one write, because they are only ever true together: a folder
/// is on the branch it was cut for, and that name was either drawn here or
/// typed by somebody. The rest of `source` -- the remote it came from, what it
/// grew out of -- is what it was, since a rename changes neither.
///
/// `drawn` is dropped by passing `None`, which is what a rename does: the name
/// is no longer the one nobody chose.
pub fn set_folder_branch(desk_name: &str, cwd: &Path, branch: &str, drawn: Option<&str>) -> Result<()> {
    set_folder_branch_at(&config_file_path(), desk_name, cwd, branch, drawn)
}

/// The same, told which settings file to edit.
pub fn set_folder_branch_at(
    path: &Path,
    desk_name: &str,
    cwd: &Path,
    branch: &str,
    drawn: Option<&str>,
) -> Result<()> {
    with_folders(path, desk_name, |folders| {
        let Some(g) = find_folder(folders, cwd) else {
            return Ok(());
        };
        // A folder written by hand may have no source at all, and one is not
        // invented here: what a branch grew from cannot be worked out after
        // the fact, and half a source is worse than none
        let Some(o) = g.get_mut("source").and_then(|s| s.as_object_mut()) else {
            return Ok(());
        };
        o.insert("branch".into(), serde_json::json!(branch));
        match drawn {
            Some(name) => o.insert("drawn".into(), serde_json::json!(name)),
            None => o.shift_remove("drawn"),
        };
        Ok(())
    })
}

/// A folder told to work somewhere else.
///
/// Everything the folder said about itself stays -- its name, its colour, its
/// tabs, what it is a piece of -- because this is the same folder standing in
/// a different place, not a new one. The settings are shared by every machine
/// that reads them, so this is the answer for "the path is wrong", not for
/// "this machine keeps it elsewhere".
pub fn move_folder(desk_name: &str, cwd: &Path, to: &Path) -> Result<()> {
    move_folder_at(&config_file_path(), desk_name, cwd, to)
}

/// The same, told which settings file to edit.
fn move_folder_at(path: &Path, desk_name: &str, cwd: &Path, to: &Path) -> Result<()> {
    with_folders(path, desk_name, |folders| {
        if folders.iter().any(|g| folder_is(g, to)) {
            anyhow::bail!(crate::i18n::tp(
                "err.folder.already_here",
                &[("path", &to.display().to_string())]
            ));
        }
        let Some(o) = find_folder(folders, cwd).and_then(|g| g.as_object_mut()) else {
            return Ok(());
        };
        o.insert("cwd".into(), serde_json::json!(to.display().to_string()));
        Ok(())
    })
}

/// Takes a folder out of the list, and its tabs with it.
///
/// The folder on disk is not touched. Closing a thing on screen and deleting
/// somebody's work are different acts, and only one of them can be undone by
/// opening it again.
pub fn remove_folder(desk_name: &str, cwd: &Path) -> Result<()> {
    take_folder(desk_name, cwd).map(|_| ())
}

/// A folder taken out of the list: where it stood, and everything it said
/// there, its tabs included
pub type TakenFolder = (usize, serde_json::Value);

/// The state file keeping the MicroVM folders taken off a list, by machine
const OFF_LIST: &str = "microvm-off-list.json";

/// The MicroVM folders taken off a desk's list whose machines were kept: by
/// machine, the desk and the folder's entry as it stood. A machine is a
/// folder on a MicroVM, and one taken off the list is found again only here
/// -- nothing on the machine says where on it the folder was, or what its
/// tabs were
pub fn off_list() -> serde_json::Map<String, serde_json::Value> {
    std::fs::read_to_string(state_path(OFF_LIST))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&t).ok())
        .unwrap_or_default()
}

fn write_off_list(all: &serde_json::Map<String, serde_json::Value>) -> Result<()> {
    crate::crypto::write_atomic(&state_path(OFF_LIST), &serde_json::to_string_pretty(all)?)?;
    Ok(())
}

/// Remembers a MicroVM folder taken off `desk`'s list (the desk's uid), by its machine, so it
/// can be put back ([`put_back_on_list`]). A folder that names no machine is
/// not a MicroVM's, and is not kept
pub fn keep_off_list(desk: &str, (_, entry): &TakenFolder) -> Result<()> {
    let Some(id) = entry.get("sandbox").and_then(|s| s.as_str()).map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(());
    };
    let mut all = off_list();
    all.insert(id.to_string(), serde_json::json!({ "desk": desk, "entry": entry }));
    write_off_list(&all)
}

/// Puts the folder of machine `id` back on the list it was taken off, at its
/// end, as it stood -- its tabs included. The desk it came from; the one
/// named `fallback` when that desk is gone
pub fn put_back_on_list(id: &str, fallback: &str) -> Result<()> {
    let mut all = off_list();
    let Some(kept) = all.get(id).cloned() else {
        anyhow::bail!(crate::i18n::t("settings.machines.no_restore"));
    };
    let entry = kept.get("entry").cloned().unwrap_or_default();
    let desk = kept.get("desk").and_then(|d| d.as_str()).unwrap_or_default().to_string();
    let desks = load().map(|c| c.resolve_desks().0).unwrap_or_default();
    // The desk by who it is (`keep_off_list` is handed its uid): renamed
    // since, it is still where the folder goes back
    let desk = match desks.iter().any(|d| d.uid == desk) {
        true => desk,
        false => fallback.to_string(),
    };
    put_folder_back(&desk, &(usize::MAX, entry))?;
    all.remove(id);
    write_off_list(&all)
}

/// Forgets what was kept of every machine the service no longer has, told
/// the ones it has: deleted outside this app, there is nothing to put back
pub fn prune_off_list(there: &std::collections::HashSet<String>) {
    let mut all = off_list();
    let before = all.len();
    all.retain(|id, _| there.contains(id));
    if all.len() != before {
        let _ = write_off_list(&all);
    }
}

/// Forgets what was kept of machine `id`'s folder: the machine is gone
pub fn forget_off_list(id: &str) {
    let mut all = off_list();
    if all.remove(id).is_some() {
        let _ = write_off_list(&all);
    }
}

/// [`remove_folder`], keeping what was taken so it can be put back
/// ([`put_folder_back`]). A worktree whose folder would not delete is offered
/// back to the list as it was, not as a new folder with no tabs
pub fn take_folder(desk_name: &str, cwd: &Path) -> Result<Option<TakenFolder>> {
    take_folder_at(&config_file_path(), desk_name, cwd)
}

/// The same, told which settings file to edit
fn take_folder_at(path: &Path, desk_name: &str, cwd: &Path) -> Result<Option<TakenFolder>> {
    let mut taken = None;
    with_folders(path, desk_name, |folders| {
        let at = folders.iter().position(|g| folder_is(g, cwd));
        if let Some(i) = at {
            // A desk with no folders left has no list to draw and nothing to
            // start a tab in. Asked only of a folder that is actually on the
            // list: a worktree git knows and the desk never listed is being
            // deleted from disk, and it cannot be the last of anything
            if folders.len() <= 1 {
                anyhow::bail!(crate::i18n::t("err.worktree.last_folder"));
            }
            taken = Some((i, folders.remove(i)));
        }
        Ok(())
    })?;
    Ok(taken)
}

/// Puts a folder [`take_folder`] took back where it stood. A list that has
/// since grown shorter gets it at the end, and a list that has the folder
/// again is left as it is
pub fn put_folder_back(desk_name: &str, taken: &TakenFolder) -> Result<()> {
    put_folder_back_at(&config_file_path(), desk_name, taken)
}

/// The same, told which settings file to edit
fn put_folder_back_at(path: &Path, desk_name: &str, (at, entry): &TakenFolder) -> Result<()> {
    with_folders(path, desk_name, |folders| {
        // The same folder is the same path on the same machine: one of that
        // path on another machine is not it, and does not stop it going back
        let host = entry.get("host").and_then(|h| h.as_str());
        let cwd = entry
            .get("cwd")
            .and_then(|c| c.as_str())
            .map(resolve_folder_cwd)
            .map(|c| std::path::PathBuf::from(crate::uistate::place_key(host, &c)));
        if cwd.is_some_and(|cwd| folders.iter().any(|g| folder_is(g, &cwd))) {
            return Ok(());
        }
        folders.insert((*at).min(folders.len()), entry.clone());
        Ok(())
    })
}

/// Whether a folder of the list works in `cwd` -- a path, or a place key
/// naming the machine as well (`uistate::place_key`): two machines can have
/// the same path, and a key naming one is never the other's folder
fn folder_is(g: &serde_json::Value, cwd: &Path) -> bool {
    let (on, at) = crate::uistate::place_of(cwd);
    let host = g.get("host").and_then(|h| h.as_str()).map(str::trim).filter(|h| !h.is_empty());
    let Some(written) = g.get("cwd").and_then(|c| c.as_str()).map(resolve_folder_cwd) else { return false };
    match (on.as_deref().map(str::trim), host) {
        // On this PC: the same folder however it is spelled -- a slash the
        // other way, a different case, a separator at the end. Compared as
        // the strings, the write that was meant for it found nothing and was
        // dropped without a word
        (None, None) => crate::uistate::same_folder(&written, &at),
        // On another machine: that machine's, and a path there is its own
        // to read, so only the separator at the end is let go of. A bare
        // path naming one -- from a page older than place keys -- is still
        // the first folder of that path anywhere
        (Some(h), Some(there)) if h != there => false,
        (Some(_), None) => false,
        _ => written.to_string_lossy().trim_end_matches('/') == at.to_string_lossy().trim_end_matches('/'),
    }
}

/// The group working in this folder, if it is in the list. `cwd` as
/// [`folder_is`] takes it
fn find_folder<'a>(
    groups: &'a mut [serde_json::Value],
    cwd: &Path,
) -> Option<&'a mut serde_json::Value> {
    groups.iter_mut().find(|g| folder_is(g, cwd))
}

/// Which tab a line in the settings has to be, to be the one meant.
///
/// A tab is found by where it stands, and then checked: the file is a person's
/// own and can have changed since it was read, and taking out whatever now
/// stands in that place would be taking out somebody else
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabMark {
    /// The name automation calls it, as settled on reading (see
    /// `settle_tab_ids`) -- so it is known even when the file never wrote one
    pub id: Option<String>,
    /// Who it is, as settled on reading -- so it is known even when the file
    /// never wrote one, and written down beside the line when it goes
    /// anywhere ([`TabMark::stamp`])
    pub uid: Option<String>,
    pub name: Option<String>,
    pub argv: Vec<String>,
    /// The folder it works in. Copies of one folder's tabs carry the same name
    /// and the same command, and only this tells them apart
    pub folder: Option<std::path::PathBuf>,
}

impl TabMark {
    pub fn of(desk: &Desk, t: &FlatTab) -> Self {
        Self {
            id: t.cfg.id.clone(),
            uid: t.cfg.uid.clone(),
            name: t.cfg.name.clone(),
            argv: t.cfg.command.argv(),
            folder: desk.cwd_of(t),
        }
    }

    /// Write down who the tab is on its line, when the line never said. A
    /// line that did not is read as the uid worked out from its desk and its
    /// name; taken out, renamed or moved, it would be worked out again from
    /// somewhere else, and be somebody else
    fn stamp(&self, line: &mut serde_json::Map<String, serde_json::Value>) {
        let unsaid = line.get("uid").and_then(|v| v.as_str()).map(str::trim).is_none_or(str::is_empty);
        if unsaid && let Some(uid) = self.uid.as_deref().map(str::trim).filter(|u| !u.is_empty()) {
            line.insert("uid".into(), serde_json::json!(uid));
        }
    }

    /// Whether this folder is the one it works in
    fn works_in(&self, group: &serde_json::Value) -> bool {
        let here = group
            .get("cwd")
            .and_then(|c| c.as_str())
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .map(resolve_folder_cwd);
        here == self.folder
    }

    /// Whether this line is that tab. A line that wrote its own id is that id
    /// and nothing else; one that did not is its name and its command
    fn fits(&self, line: &serde_json::Value) -> bool {
        // Who it is, when both say: the surest answer there is
        let uid = line.get("uid").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
        if let (Some(written), Some(mine)) = (uid, self.uid.as_deref()) {
            return written == mine;
        }
        let written = line.get("id").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
        match written {
            Some(id) => self.id.as_deref() == Some(id),
            None => {
                // A blank name is no name, as it is read (`TabConfig::name`)
                let name = line.get("name").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()).map(str::to_string);
                let argv = line
                    .get("command")
                    .and_then(|c| serde_json::from_value::<CommandSpec>(c.clone()).ok())
                    .map(|c| c.argv())
                    .unwrap_or_default();
                name == self.name && argv == self.argv
            }
        }
    }
}

/// A tab taken out of the settings, with what it takes to put it back where it
/// stood.
#[derive(Debug, Clone, PartialEq, serde::Serialize, Deserialize)]
pub struct TakenTab {
    /// The line itself, as the person wrote it, without its children -- they
    /// stay behind (see `take_tab_at`)
    pub line: serde_json::Value,
    /// The folder it was working in, as the settings spell it. Absent for the
    /// folder that names none
    #[serde(default)]
    pub folder: Option<String>,
    /// Where in that folder: its place in the list, then in its parent's
    /// children, outermost first
    pub path: Vec<usize>,
    /// What it answered to when it was taken, so the same name can be given
    /// back to a line that never wrote one
    #[serde(default)]
    pub id: Option<String>,
}

/// Takes one tab out of a desk's settings.
///
/// `written` is its position among the desk's tabs as they are read
/// (`Desk::tabs`), and `mark` says what should be standing there. The line
/// goes; its children do not. They move up into its place, in their order,
/// because closing one tab is not closing the tabs drawn under it -- that
/// indent is only how they are shown.
pub fn take_tab(desk_name: &str, written: usize, mark: &TabMark) -> Result<TakenTab> {
    take_tab_at(&config_file_path(), desk_name, written, mark)
}

/// Where the tab `written` stands in `folders`: its folder, and the list
/// positions down to its line, outermost first. Where it should be, and
/// failing that, wherever it is now -- the file may have gained or lost a tab
/// above it since it was read (two tabs closed in a row are exactly that)
fn tab_spot(folders: &[serde_json::Value], written: usize, mark: &TabMark) -> Result<(usize, Vec<usize>)> {
    // Every line, in the order the desk reads them: folder by folder, each
    // tab followed by its children
    fn walk(list: &[serde_json::Value], at: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
        for (i, line) in list.iter().enumerate() {
            at.push(i);
            out.push(at.clone());
            if let Some(kids) = line.get("children").and_then(|c| c.as_array()) {
                walk(kids, at, out);
            }
            at.pop();
        }
    }
    let mut spots: Vec<(usize, Vec<usize>)> = Vec::new();
    for (fi, g) in folders.iter().enumerate() {
        // Desk::tabs contains only unarchived folders. Keep that ordering,
        // and never fall back to a hidden namesake when a target has gone.
        if g.get("parked").and_then(|v| v.as_bool()) == Some(true) { continue; }
        let mut paths = Vec::new();
        if let Some(list) = g.get("tabs").and_then(|t| t.as_array()) {
            walk(list, &mut Vec::new(), &mut paths);
        }
        spots.extend(paths.into_iter().map(|p| (fi, p)));
    }
    let line_at = |fi: usize, p: &[usize]| -> Option<&serde_json::Value> {
        let mut list = folders.get(fi)?.get("tabs")?.as_array()?;
        let (last, up) = p.split_last()?;
        for i in up {
            list = list.get(*i)?.get("children")?.as_array()?;
        }
        list.get(*last)
    };
    let is_it = |(fi, p): &&(usize, Vec<usize>)| {
        mark.works_in(&folders[*fi]) && line_at(*fi, p).is_some_and(|l| mark.fits(l))
    };
    spots
        .get(written)
        .filter(is_it)
        .or_else(|| spots.iter().find(is_it))
        .cloned()
        .ok_or_else(|| anyhow::anyhow!(crate::i18n::t("err.tab.not_in_settings")))
}

/// The list the line at `p` in folder `fi` stands in, and its index there
/// (see [`tab_spot`])
fn tab_list_mut<'a>(
    folders: &'a mut [serde_json::Value],
    fi: usize,
    p: &[usize],
) -> Option<(&'a mut Vec<serde_json::Value>, usize)> {
    let mut list = folders.get_mut(fi)?.get_mut("tabs")?.as_array_mut()?;
    let (last, up) = p.split_last()?;
    for i in up {
        list = list.get_mut(*i)?.get_mut("children")?.as_array_mut()?;
    }
    Some((list, *last))
}

/// A person naming any tab, found by where it is written and who it is, the
/// way one is moved to a folder. The name automation calls it, settled when
/// the settings were read, is written down beside the name when the line had
/// none: the board knows the row by it, and a row whose name it came from
/// would otherwise come back from the reload as another row
pub fn rename_tab_written(desk_name: &str, written: usize, mark: &TabMark, name: &str) -> Result<()> {
    rename_tab_written_at(&config_file_path(), desk_name, written, mark, name)
}

/// The same, told which settings file to edit.
pub fn rename_tab_written_at(path: &Path, desk_name: &str, written: usize, mark: &TabMark, name: &str) -> Result<()> {
    with_folders(path, desk_name, |folders| {
        let (fi, p) = tab_spot(folders, written, mark)?;
        let (list, last) = tab_list_mut(folders, fi, &p).expect("walked just above");
        let Some(o) = list[last].as_object_mut() else {
            anyhow::bail!(crate::i18n::t("err.tab.not_in_settings"));
        };
        let unnamed = o.get("id").and_then(|v| v.as_str()).map(str::trim).is_none_or(str::is_empty);
        if unnamed && let Some(id) = mark.id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            o.insert("id".into(), serde_json::json!(id));
        }
        mark.stamp(o);
        match name.trim() {
            "" => {
                o.shift_remove("name");
            }
            n => {
                o.insert("name".into(), serde_json::json!(n));
            }
        }
        Ok(())
    })
}

/// The same, told which settings file to edit.
pub fn take_tab_at(path: &Path, desk_name: &str, written: usize, mark: &TabMark) -> Result<TakenTab> {
    let mut taken = None;
    with_folders(path, desk_name, |folders| {
        let (fi, p) = tab_spot(folders, written, mark)?;
        // Where it stood, by place key: a folder of that path on another
        // machine is not where it goes back to
        let host = folders[fi].get("host").and_then(|h| h.as_str()).map(str::to_string);
        let folder = folders[fi]
            .get("cwd")
            .and_then(|c| c.as_str())
            .map(|c| crate::uistate::place_key(host.as_deref(), std::path::Path::new(c)));
        let (list, last) = tab_list_mut(folders, fi, &p).expect("walked just above");
        let last = &last;
        let mut line = list.remove(*last);
        if let Some(o) = line.as_object_mut() {
            mark.stamp(o);
        }
        let kids = line
            .as_object_mut()
            .and_then(|o| o.shift_remove("children"))
            .and_then(|c| match c {
                serde_json::Value::Array(a) => Some(a),
                _ => None,
            })
            .unwrap_or_default();
        for (n, kid) in kids.into_iter().enumerate() {
            list.insert(*last + n, kid);
        }
        taken = Some(TakenTab { line, folder, path: p, id: mark.id.clone() });
        Ok(())
    })?;
    taken.ok_or_else(|| anyhow::anyhow!(crate::i18n::t("err.tab.not_in_settings")))
}

/// Puts a tab taken out of the settings back where it stood. Returns the name
/// automation will call it.
///
/// Its folder is found by path; a folder that has been closed since is opened
/// again, since that is where the tab works. Its place is kept as far as the
/// list still reaches -- a parent that has gone leaves it at the level that is
/// still there. And it is given a name nobody else is using: two tabs answering
/// to one name would hand the other one's work to whichever came first, and
/// reading the settings settles such a clash by renaming whichever stands later
/// -- which could be the tab that never left.
pub fn put_tab_back(desk_name: &str, taken: &TakenTab) -> Result<String> {
    put_tab_back_at(&config_file_path(), desk_name, taken)
}

/// The same, told which settings file to edit.
pub fn put_tab_back_at(path: &Path, desk_name: &str, taken: &TakenTab) -> Result<String> {
    let mut given = String::new();
    with_folders(path, desk_name, |folders| {
        fn ids(list: &[serde_json::Value], out: &mut std::collections::HashSet<String>) {
            for line in list {
                if let Some(id) = line.get("id").and_then(|v| v.as_str()).map(str::trim)
                    && !id.is_empty()
                {
                    out.insert(id.to_string());
                }
                if let Some(kids) = line.get("children").and_then(|c| c.as_array()) {
                    ids(kids, out);
                }
            }
        }
        let mut used = std::collections::HashSet::new();
        for g in folders.iter() {
            if let Some(list) = g.get("tabs").and_then(|t| t.as_array()) {
                ids(list, &mut used);
            }
        }
        let mut line = taken.line.clone();
        if !line.is_object() {
            anyhow::bail!(crate::i18n::t("err.tab.not_in_settings"));
        }
        let written = line.get("id").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
        let base = written.map(str::to_string).or_else(|| taken.id.clone()).unwrap_or_else(|| {
            let name = line.get("name").and_then(|v| v.as_str()).unwrap_or_default().to_string();
            match slug_id(&name).is_empty() {
                false => slug_id(&name),
                true => "tab".into(),
            }
        });
        given = unique_id(&base, &used);
        line["id"] = serde_json::json!(given);

        let at = taken.folder.as_deref().and_then(|f| folders.iter().position(|g| folder_is(g, std::path::Path::new(f))));
        let fi = match (at, &taken.folder) {
            (Some(i), _) => i,
            (None, Some(c)) => {
                // Opened again where it was, on the machine it was on
                let (host, cwd) = crate::uistate::place_of(std::path::Path::new(c));
                let mut folder = serde_json::json!({ "cwd": cwd.display().to_string(), "tabs": [] });
                if let Some(h) = host {
                    folder["host"] = serde_json::json!(h);
                }
                folders.push(folder);
                folders.len() - 1
            }
            // The folder that names no path is the first one, and there is
            // always one to put it in
            (None, None) => {
                if folders.is_empty() {
                    folders.push(serde_json::json!({ "tabs": [] }));
                }
                0
            }
        };
        if !folders[fi].get("tabs").is_some_and(|t| t.is_array()) {
            folders[fi]["tabs"] = serde_json::json!([]);
        }
        let mut list = folders[fi]["tabs"].as_array_mut().expect("made just above");
        let (last, up) = taken.path.split_last().map(|(l, u)| (*l, u)).unwrap_or((usize::MAX, &[]));
        for i in up {
            if list.get(*i).is_none_or(|l| !l.is_object()) {
                break;
            }
            if !list[*i].get("children").is_some_and(|c| c.is_array()) {
                list[*i]["children"] = serde_json::json!([]);
            }
            list = list[*i]["children"].as_array_mut().expect("made just above");
        }
        let at = last.min(list.len());
        list.insert(at, line);
        Ok(())
    })?;
    Ok(given)
}

/// Moves one tab into the folder at `cwd`, which the desk gains if it does not
/// have it yet. Returns the name automation calls the tab by.
///
/// Taking the line out and putting it back is the whole of it: `put_tab_back`
/// already knows how to find a folder by its path, and how to open one the list
/// does not have, so there is no second way of writing a tab's folder that
/// could come to disagree with the first. It joins its new folder at the end --
/// where it stood among the tabs it has left is not a place in the folder it is
/// arriving in
pub fn move_tab_to_folder(desk_name: &str, written: usize, mark: &TabMark, cwd: &Path) -> Result<String> {
    move_tab_to_folder_at(&config_file_path(), desk_name, written, mark, cwd)
}

/// The same, told which settings file to edit.
pub fn move_tab_to_folder_at(
    path: &Path,
    desk_name: &str,
    written: usize,
    mark: &TabMark,
    cwd: &Path,
) -> Result<String> {
    let mut taken = take_tab_at(path, desk_name, written, mark)?;
    taken.folder = Some(cwd.display().to_string());
    taken.path = vec![usize::MAX];
    put_tab_back_at(path, desk_name, &taken)
}

/// Takes a page out of a desk's `browsers` list -- the older way of opening
/// one beside the desk, still read. Returns where it stood and the line itself.
pub fn take_browser(desk_name: &str, id: &str) -> Result<(usize, serde_json::Value)> {
    take_browser_at(&config_file_path(), desk_name, id)
}

pub fn take_browser_at(path: &Path, desk_name: &str, id: &str) -> Result<(usize, serde_json::Value)> {
    with_listed_desk(path, desk_name, |w| {
        let list = w
            .get_mut("browsers")
            .and_then(|b| b.as_array_mut())
            .ok_or_else(|| anyhow::anyhow!(crate::i18n::t("err.tab.not_in_settings")))?;
        let at = list
            .iter()
            .position(|b| b.get("id").and_then(|v| v.as_str()) == Some(id))
            .ok_or_else(|| anyhow::anyhow!(crate::i18n::t("err.tab.not_in_settings")))?;
        Ok((at, list.remove(at)))
    })
}

/// Puts such a page back where it stood.
pub fn put_browser_back(desk_name: &str, at: usize, line: &serde_json::Value) -> Result<()> {
    put_browser_back_at(&config_file_path(), desk_name, at, line)
}

pub fn put_browser_back_at(path: &Path, desk_name: &str, at: usize, line: &serde_json::Value) -> Result<()> {
    with_listed_desk(path, desk_name, |w| {
        if !w.get("browsers").is_some_and(|b| b.is_array()) {
            w["browsers"] = serde_json::json!([]);
        }
        let list = w["browsers"].as_array_mut().expect("made just above");
        list.insert(at.min(list.len()), line.clone());
        Ok(())
    })
}

/// One entry of the settings' `desks` list, handed over to be changed and
/// written back. Only for what lives on that entry itself rather than in the
/// file it may name -- the folders go through `with_folders`
fn with_listed_desk<T>(
    path: &Path,
    desk_name: &str,
    edit: impl FnOnce(&mut serde_json::Value) -> Result<T>,
) -> Result<T> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|_| "{}".into());
    let mut root: serde_json::Value = serde_json::from_str(without_bom(&text)).with_context(|| {
        crate::i18n::tp("err.config.json_invalid", &[("path", &path.display().to_string())])
    })?;
    // A desk copied by hand is told from the one it copies, as reading
    // tells it, and written down so with the change
    settle_doc_copies(&mut root);
    let w = root
        .get_mut("desks")
        .and_then(|w| w.as_array_mut())
        .and_then(|a| a.iter_mut().find(|w| desk_is(w, desk_name)))
        .ok_or_else(|| anyhow::anyhow!(crate::i18n::t("err.worktree.no_desk")))?;
    let out = edit(w)?;
    crate::crypto::write_atomic(path, &serde_json::to_string_pretty(&root)?)?;
    Ok(out)
}

/// Whether the desk entry `w` is the desk `key` names.
///
/// `key` is the desk's uid -- what every caller that has the desk in hand
/// passes, and the only answer that is never another desk's: two desks can be
/// given one name, and a desk can be renamed while work for it is still
/// running. The uid is the written one, else the one reading works out
/// ([`derived_desk_uid`]). A key that is not a uid is a name, from a caller
/// that knows the desk only by what it is called (a script naming it)
pub(crate) fn desk_is(w: &serde_json::Value, key: &str) -> bool {
    let text = |k: &str| w.get(k).and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
    if is_tab_uid(key) {
        let uid = text("uid").map(str::to_string).unwrap_or_else(|| derived_desk_uid(&desk_scope(text("id"), text("name"))));
        return uid == key;
    }
    w.get("name").and_then(|n| n.as_str()) == Some(key)
}

/// Opens a desk's groups, hands them over to be changed, and writes the
/// result back where it came from.
///
/// One way in, because there are three things that change a group and each of
/// them would otherwise carry its own copy of "find the desk, follow it
/// to the file it lives in, fold the loose tabs, write it out atomically".
fn with_folders(
    path: &Path,
    desk_name: &str,
    edit: impl FnOnce(&mut Vec<serde_json::Value>) -> Result<()>,
) -> Result<()> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|_| "{}".into());
    // A file that is there and cannot be read is a person's settings halfway
    // through an edit, not an empty file: writing an answer over it would
    // throw away everything else in it
    let mut root: serde_json::Value = serde_json::from_str(without_bom(&text)).with_context(|| {
        crate::i18n::tp("err.config.json_invalid", &[("path", &path.display().to_string())])
    })?;

    // A desk copied by hand is told from the one it copies, as reading
    // tells it, and written down so with the change
    settle_doc_copies(&mut root);
    // A desk kept in a file of its own is edited there; the entry in the
    // settings only names it
    let mut file_at: Option<std::path::PathBuf> = None;
    {
        let list = root
            .get("desks")
            .and_then(|w| w.as_array())
            .map(|a| a.to_vec())
            .unwrap_or_default();
        for w in list {
            if desk_is(&w, desk_name) {
                if let Some(f) = w.get("file").and_then(|f| f.as_str()) {
                    file_at = Some(resolve_data_path(f));
                }
                break;
            }
        }
    }
    let mut side = match &file_at {
        Some(p) => Some(serde_json::from_str::<serde_json::Value>(without_bom(
            &std::fs::read_to_string(p)?,
        ))?),
        None => None,
    };
    #[allow(clippy::let_and_return)]

    // The object that holds the groups: the desk's own, the file it names,
    // or the settings themselves when no desk was ever made. That last one is
    // read as a desk called DEFAULT and asked for by that name, so a file with
    // no list of desks answers to any name at all
    let unlisted = root
        .get("desks")
        .and_then(|w| w.as_array())
        .is_none_or(|a| a.is_empty());
    let holder: &mut serde_json::Value = match (&mut side, desk_name.is_empty() || unlisted) {
        (Some(v), _) => v,
        (None, true) => &mut root,
        (None, false) => root
            .get_mut("desks")
            .and_then(|w| w.as_array_mut())
            .and_then(|a| {
                a.iter_mut()
                    .find(|w| desk_is(w, desk_name))
            })
            .ok_or_else(|| anyhow::anyhow!(crate::i18n::t("err.worktree.no_desk")))?,
    };
    ensure_folders(holder);

    let folders = holder
        .get_mut("folders")
        .and_then(|g| g.as_array_mut())
        .ok_or_else(|| anyhow::anyhow!(crate::i18n::t("err.worktree.no_desk")))?;
    edit(folders)?;

    let out = |v: &serde_json::Value| serde_json::to_string_pretty(v).unwrap_or_default();
    match (&side, &file_at) {
        (Some(v), Some(p)) => crate::crypto::write_atomic(p, &out(v))?,
        _ => crate::crypto::write_atomic(path, &out(&root))?,
    }
    Ok(())
}

/// Makes sure there is a list of folders to put something in.
///
/// Tabs written the old way -- beside the folders rather than inside one --
/// are read as the first folder's (`foldered_with`). They are written into
/// it here, before anything is added, so that a folder added after them does
/// not become "the first" and take them: adding an empty folder to a
/// desk written the old way used to move every tab it had into it.
pub(crate) fn ensure_folders(holder: &mut serde_json::Value) {
    if !holder.get("folders").map(|f| f.is_array()).unwrap_or(false) {
        holder["folders"] = serde_json::json!([]);
    }
    let legacy = holder
        .as_object_mut()
        .and_then(|o| o.shift_remove("tabs"))
        .and_then(|t| t.as_array().cloned())
        .filter(|t| !t.is_empty());
    if let Some(mut legacy) = legacy {
        let folders = holder["folders"].as_array_mut().expect("made just above");
        if folders.is_empty() {
            folders.push(serde_json::json!({ "tabs": [] }));
        }
        match folders[0].get_mut("tabs").and_then(|t| t.as_array_mut()) {
            Some(had) => had.append(&mut legacy),
            None => folders[0]["tabs"] = serde_json::Value::Array(legacy),
        }
    }
}

/// The saved folder a new tab would enter. Resolve it once, so validation
/// and insertion cannot choose different folders with the same path.
/// A folder on the machine `host` names is preferred: two machines can each
/// have a folder at the same path, and a tab for one of them belongs in that one
fn folder_at_on(
    holder: &serde_json::Value,
    cwd: Option<&Path>,
    host: Option<&str>,
) -> Option<usize> {
    let folders = holder.get("folders")?.as_array()?;
    let same = |g: &serde_json::Value| {
        let here = g.get("cwd").and_then(|c| c.as_str()).map(resolve_folder_cwd);
        match (here.as_deref(), cwd) {
            (Some(here), Some(want)) => crate::uistate::same_folder(here, want),
            (None, None) => true,
            _ => false,
        }
    };
    // On the machine named; with none named, this PC's folder of that path
    // before one of the same path elsewhere
    let on = |g: &serde_json::Value| g.get("host").and_then(|h| h.as_str()).map(str::trim) == host;
    folders
        .iter()
        .position(|g| same(g) && on(g))
        .or_else(|| host.is_none().then(|| folders.iter().position(same)).flatten())
}

/// Copies of tabs need names automation can still tell apart. The one it uses
/// is the id, so that is the one that takes the folder's mark; the name on
/// screen is left alone, because the heading above it already says which
/// branch this is
fn retag(tabs: serde_json::Value, mark: &str) -> serde_json::Value {
    let mut out = tabs;
    fn walk(v: &mut serde_json::Value, mark: &str) {
        let Some(list) = v.as_array_mut() else { return };
        for t in list {
            if let Some(id) = t.get("id").and_then(|i| i.as_str()).map(str::to_string) {
                t["id"] = serde_json::json!(format!("{id}@{mark}"));
            }
            // A copy is a tab of its own: it is given its own uid when it
            // is written, and keeps nothing of the original's records
            if let Some(o) = t.as_object_mut() {
                o.remove("uid");
            }
            if let Some(kids) = t.get_mut("children") {
                walk(kids, mark);
            }
        }
    }
    walk(&mut out, mark);
    out
}

/// Write down which issue or pull request a folder was made for
pub fn set_folder_work_item(desk_name: &str, cwd: &Path, item: &str) -> Result<()> {
    with_folders(&config_file_path(), desk_name, |folders| {
        let found = folders.iter_mut().find(|g| {
            // By place key when there is one; a bare path as it always was
            let (on, at) = crate::uistate::place_of(cwd);
            let host = g.get("host").and_then(|h| h.as_str()).map(str::trim);
            g.get("cwd")
                .and_then(|c| c.as_str())
                .map(resolve_folder_cwd)
                .is_some_and(|c| crate::uistate::same_folder(&c, &at))
                && on.is_none_or(|h| host == Some(h.trim()))
        });
        if let Some(obj) = found.and_then(|g| g.as_object_mut()) {
            obj.insert("work_item".into(), serde_json::Value::String(item.to_string()));
        }
        Ok(())
    })
}

/// A group's folder as an absolute path, the same way launching resolves it.
pub fn resolve_folder_cwd(c: &str) -> std::path::PathBuf {
    let p = std::path::PathBuf::from(c.trim());
    // A path begun with `/` is a server's or a MicroVM's, written the way that
    // machine writes it: absolute over there, whatever Windows makes of it
    match p.is_absolute() || c.trim().starts_with('/') {
        true => p,
        false => root_dir().join(p),
    }
}

/// The names one written path may be stored under, best first.
///
/// The folder was called `projects` before it was called `desks`, and
/// settings written under either name are still out there, so a path naming
/// one is also looked for under the other. Kept apart from the looking so it
/// can be checked without a folder to look in -- the check used to change the
/// process's own working folder to make one, which every other test running
/// beside it then saw
fn data_path_candidates(p: &str) -> Vec<String> {
    let mut out = vec![p.to_string()];
    if let Some(rest) = p.strip_prefix("projects/") {
        out.push(format!("desks/{rest}"));
    } else if let Some(rest) = p.strip_prefix("desks/") {
        out.push(format!("projects/{rest}"));
    }
    out
}

/// Where a relative path written in the settings -- an automation folder, a
/// desk file -- is looked for, in order:
///
/// 1. the layout root (`root_dir`): the person's own folder, where the
///    settings screen writes and where a carried-over `scripts\` lands;
/// 2. what ships with the program (`shipped_dir`), such as the examples.
///    The same place as 1 for the download, the read-only package folder
///    for the Store copy, and `Contents/Resources` inside a Mac's `.app`;
/// 3. the working folder, for a path typed relative to wherever the program
///    was started from.
///
/// Nothing found means a place to make it, and that is the root: the one of
/// the three that is always writable. The Store copy used to look only in 2
/// and 3, so a script under `%LOCALAPPDATA%\SHIKISHA-TERM\scripts` was never
/// found, and a folder the settings screen made went to the working folder
/// -- `C:\Windows\System32` when started from the Start menu.
///
/// Configs pointing at the old projects/ name also fall back to desks/ (compat)
pub fn resolve_data_path(p: &str) -> std::path::PathBuf {
    let candidates = data_path_candidates(p);
    let root = root_dir();
    let mut dirs = vec![root.clone()];
    let shipped = shipped_dir();
    if shipped != root {
        dirs.push(shipped);
    }
    for cand in &candidates {
        for dir in &dirs {
            let full = dir.join(cand);
            if full.exists() {
                return full;
            }
        }
        let local = std::path::PathBuf::from(cand);
        if local.exists() {
            return local;
        }
    }
    root.join(p)
}

impl Config {
    /// Resolve the desk definitions.
    /// If desks isn't defined, inline tabs are treated as a single unnamed desk
    pub fn resolve_desks(&self) -> (Vec<Desk>, Vec<String>) {
        let mut out = Vec::new();
        let mut errors = Vec::new();
        if self.desks.is_empty() {
            // Tabs written the old way, with no folder around them, are still
            // a screenful of work somebody arranged
            if !self.folders.is_empty() || !self.tabs.is_empty() {
                let (folders, tabs, moved) =
                    resolve_folders(&foldered_with(&self.folders, &self.tabs), &[], &self.hosts, "");
                errors.extend(moved_note("DEFAULT", &moved));
                out.push(Desk {
                    name: "DEFAULT".into(),
                    id: String::new(),
                    uid: derived_desk_uid(""),
                    folders,
                    tabs,
                    automation: None,
                    browsers: Vec::new(),
                    secrets_allow: Vec::new(),
                    secrets_allow_all: false,
                    stops: Vec::new(),
                    // A screenful written before desks existed has nothing of
                    // its own registered, and there is no app answer to lend it
                    notify: Default::default(),
                    primary_notify: None,
                    capabilities: Default::default(),
                    automation_permissions: Default::default(),
                    projects: Vec::new(),
                    git_accounts: self.git_accounts.clone(),
                    summary_ai: None,
                    rename_branch: None,
                });
            }
            hide_archived_tabs(&mut out);
            return (out, errors);
        }
        for desk in &self.desks {
            #[allow(clippy::type_complexity)]
            let (folder_defs, file_name, file_lua, file_secrets, file_stops): (
                Vec<FolderConfig>,
                Option<String>,
                Option<String>,
                (Vec<String>, bool),
                Vec<StopCond>,
            ) = match &desk.file {
                Some(f) => match read_json::<DeskFile>(&resolve_data_path(f)) {
                    Ok(p) => (
                        foldered_with(&p.folders, &p.tabs),
                        p.name,
                        p.automation.or(p.lua),
                        (p.secrets_allow, p.secrets_allow_all),
                        p.stops,
                    ),
                    Err(e) => {
                        errors.push(format!("{}: {e:#}", desk.name));
                        continue;
                    }
                },
                None => (
                    foldered_with(&desk.folders, &desk.tabs),
                    None,
                    None,
                    (Vec::new(), false),
                    Vec::new(),
                ),
            };
            // Each project's protected branches go to its folders here, so a
            // folder still has the one answer it has always had -- its own,
            // or the one handed down to it by the project it is in
            // What its tabs' uids are worked out under, when a line has none:
            // the desk as written where the tabs are written -- its own file
            // for a desk kept in one, which is all the carrying-forward of
            // that file can see (`migrate::to_0_24_0`)
            let scope = match &desk.file {
                Some(_) => desk_scope(None, file_name.as_deref()),
                None => desk_scope(desk.id.as_deref(), Some(&desk.name)),
            };
            let (folders, tabs, moved) = resolve_folders(&folder_defs, &desk.projects, &self.hosts, &scope);
            // Prefer the display name from config; fall back to the definition file's name if empty
            let name = if desk.name.is_empty() {
                file_name.unwrap_or_else(|| "UNNAMED".into())
            } else {
                desk.name.clone()
            };
            errors.extend(moved_note(&name, &moved));
            out.push(Desk {
                name,
                id: desk.id.clone().unwrap_or_default(),
                // Who it is: written, else worked out from the desk as written
                // -- the same scope its tabs' worked-out uids come from
                uid: desk
                    .uid
                    .as_deref()
                    .map(str::trim)
                    .filter(|u| !u.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| derived_desk_uid(&desk_scope(desk.id.as_deref(), Some(&desk.name)))),
                folders,
                tabs,
                // Prefer config's setting; fall back to the definition file's if absent
                automation: desk.automation.clone().or_else(|| desk.lua.clone()).or(file_lua),
                browsers: desk.browsers.clone(),
                // Prefer config's setting; fall back to the definition file's if absent
                secrets_allow: if desk.secrets_allow.is_empty() {
                    file_secrets.0
                } else {
                    desk.secrets_allow.clone()
                },
                secrets_allow_all: desk.secrets_allow_all || file_secrets.1,
                // Prefer config's setting; fall back to the definition file's if absent
                stops: if desk.stops.is_empty() { file_stops } else { desk.stops.clone() },
                notify: desk.notify.clone(),
                primary_notify: desk.primary_notify.as_deref().and_then(one_name),
                capabilities: desk.capabilities.clone(),
                automation_permissions: desk.automation_permissions.clone(),
                git_accounts: self.git_accounts.clone(),
                // Each with who it is: written, else worked out from the desk
                // as written and its name, as `fill_tab_uids` writes it
                projects: {
                    let scope = desk_scope(desk.id.as_deref(), Some(&desk.name));
                    desk.projects
                        .iter()
                        .map(|p| ProjectSpec { uid: Some(project_uid_of(&scope, p)), ..p.clone() })
                        .collect()
                },
                summary_ai: desk.summary_ai.as_deref().and_then(one_name),
                rename_branch: desk.rename_branch,
            });
        }
        errors.extend(settle_desk_ids(&mut out));
        unique_tab_uids(&mut out);
        unique_desk_uids(&mut out);
        hide_archived_tabs(&mut out);
        (out, errors)
    }
}

/// No two desks are the same desk, and no two projects anywhere the same
/// project. A uid two of them hold is a line copied by hand; the copy, the
/// later one, is given the uid the copy works out to ([`settle_copies`]), the
/// one saving the settings writes down
fn unique_desk_uids(desks: &mut [Desk]) {
    settle_copies(desks.iter_mut().map(|d| &mut d.uid), &mut Default::default());
    let projects = desks.iter_mut().flat_map(|d| d.projects.iter_mut().filter_map(|p| p.uid.as_mut()));
    settle_copies(projects, &mut Default::default());
}

/// No two tabs on any desk are the same tab. Two holding one uid is a line
/// copied by hand, within a desk or from one into another; the copy, the
/// later one, is given the uid the copy works out to ([`settle_copies`])
fn unique_tab_uids(desks: &mut [Desk]) {
    let tabs = desks.iter_mut().flat_map(|d| d.tabs.iter_mut().filter_map(|t| t.cfg.uid.as_mut()));
    settle_copies(tabs, &mut Default::default());
}

fn hide_archived_tabs(desks: &mut [Desk]) {
    for desk in desks {
        desk.tabs.retain(|t| !desk.folders[t.folder].parked);
    }
}

/// Where each desk that was open stands in the settings as read again.
///
/// One entry per desk in `before`: its place in `after`, or `None` when it is
/// gone. A desk is who it is (its uid): neither its name nor its id, which
/// can both be changed and given to another desk. Paired by name, a renamed
/// desk was taken for a deleted one and every tab running in it stopped; paired
/// by id, a desk given another's old id was handed that desk's running tabs.
/// Only a desk with no uid written, whose uid is worked out from its id, works
/// out another when its id is changed by hand: that one is found by its name,
/// and only against a desk whose uid is worked out too and that no desk before
/// answers to
pub fn pair_desks(before: &[Desk], after: &[Desk]) -> Vec<Option<usize>> {
    let mut claimed = vec![false; after.len()];
    let mut pairs: Vec<Option<usize>> = before
        .iter()
        .map(|b| {
            let j = after.iter().position(|a| !b.uid.is_empty() && a.uid == b.uid)?;
            claimed[j] = true;
            Some(j)
        })
        .collect();
    for (i, b) in before.iter().enumerate() {
        if pairs[i].is_some() || !uid_is_worked_out(&b.uid) {
            continue;
        }
        let known = |a: &Desk| before.iter().any(|x| x.uid == a.uid);
        if let Some(j) = after
            .iter()
            .enumerate()
            .position(|(j, a)| !claimed[j] && uid_is_worked_out(&a.uid) && !known(a) && a.name == b.name)
        {
            claimed[j] = true;
            pairs[i] = Some(j);
        }
    }
    pairs
}

/// Give every desk a name that is not the one on screen, and make sure no
/// two are the same.
///
/// The display name is a label a person is free to change and free to reuse --
/// two desks called "production" is nobody's mistake. What a desk's secrets
/// are filed under cannot work that way, so it is settled here: unique across
/// the settings, inferred from the display name when nothing was written, and
/// left alone once it exists. Renaming the desk on screen after that costs
/// nothing; changing this is what costs a re-entry of its passwords.
///
/// Returns a note for each one that had to be moved aside
fn settle_desk_ids(list: &mut [Desk]) -> Vec<String> {
    let mut used: std::collections::HashSet<String> = list
        .iter()
        .map(|w| w.id.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let mut seen: std::collections::HashSet<String> = Default::default();
    let mut notes = Vec::new();
    for w in list.iter_mut() {
        let written = w.id.trim().to_string();
        if !written.is_empty() && seen.insert(written.clone()) {
            w.id = written;
            continue;
        }
        let base = match written.is_empty() {
            false => written.clone(),
            true => match slug_id(&w.name) {
                s if s.is_empty() => "desk".into(),
                s => s,
            },
        };
        let id = unique_id(&base, &used);
        if !written.is_empty() {
            notes.push(crate::i18n::tp(
                "err.desk.duplicate_ids",
                &[("name", &w.name), ("old", &written), ("new", &id)],
            ));
        }
        used.insert(id.clone());
        seen.insert(id.clone());
        w.id = id;
    }
    notes
}

/// What to say when two tabs in one desk claimed the same automation name
fn moved_note(desk: &str, moved: &[String]) -> Vec<String> {
    match moved.is_empty() {
        true => Vec::new(),
        false => vec![crate::i18n::tp(
            "err.desk.duplicate_ids.tabs",
            &[("desk", desk), ("names", &moved.join(", "))],
        )],
    }
}

/// Where the program itself was installed. What ships with it and is only ever
/// read -- lang, profiles, the automation manual -- sits here, in both layouts.
pub fn exe_dir() -> std::path::PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(std::path::Path::to_path_buf))
        .unwrap_or_else(|| std::path::PathBuf::from("."))
}

/// Where what ships with the program and is only ever read -- lang, profiles,
/// the automation manual, the bridges -- sits: beside the program, except in a
/// Mac's `.app`. There the program is in `Contents/MacOS`, where nothing but
/// code may be (anything else breaks the signature), and what ships with it is
/// in `Contents/Resources`
pub fn shipped_dir() -> std::path::PathBuf {
    shipped_dir_for(&exe_dir())
}

fn shipped_dir_for(exe_dir: &std::path::Path) -> std::path::PathBuf {
    let in_app = exe_dir.file_name().is_some_and(|n| n == "MacOS")
        && exe_dir.parent().and_then(|c| c.file_name()).is_some_and(|n| n == "Contents");
    if in_app
        && let Some(resources) = exe_dir.parent().map(|c| c.join("Resources"))
        && resources.is_dir()
    {
        return resources;
    }
    exe_dir.to_path_buf()
}

/// Whether this process is running from an installed package (the Store).
///
/// `GetCurrentPackageFullName` answers `APPMODEL_ERROR_NO_PACKAGE` when the
/// process has none. Asking only for the length -- with nowhere to put the name
/// -- is the cheapest way to put the question, and the "buffer too small" answer
/// that comes back is itself a yes.
#[cfg(not(windows))]
pub fn packaged() -> bool {
    // There is no Store to be installed from here
    false
}

#[cfg(windows)]
pub fn packaged() -> bool {
    const APPMODEL_ERROR_NO_PACKAGE: u32 = 15700;
    let mut len: u32 = 0;
    let rc = unsafe {
        windows_sys::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName(
            &mut len,
            std::ptr::null_mut(),
        )
    };
    rc != APPMODEL_ERROR_NO_PACKAGE
}

/// Root of the layout that holds what belongs to the person using it: config,
/// logs, desks, and what goes with the program (see [`install_path`]). What
/// belongs to a machine -- its databases, keys and the marks of a run -- is
/// kept apart from it (see [`state_path`]).
///
/// Portable by default -- beside the exe. That is the promise the download
/// makes: unzip it anywhere, and copy the folder to another machine whole to
/// take the settings along.
///
/// A copy installed from the Store cannot keep that promise. It runs from
/// `Program Files\WindowsApps`, which is read-only to the very program stored
/// there, so the first attempt to save a setting would fail -- on a fresh
/// install, with nowhere to write the log that would say why. So an installed
/// copy keeps those things under LOCALAPPDATA instead. Nothing changes for the
/// download: unpackaged, this is the exe's own folder exactly as before.
///
/// A copy installed on Linux is in the same position and answered the same
/// way: see [`unpacked_root`].
pub fn root_dir() -> std::path::PathBuf {
    use std::sync::OnceLock;
    static ROOT: OnceLock<std::path::PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        if packaged()
            && let Some(local) = std::env::var_os("LOCALAPPDATA")
        {
            return std::path::PathBuf::from(local).join("SHIKISHA-TERM");
        }
        #[cfg(unix)]
        {
            return unpacked_root(&exe_dir(), |k| std::env::var_os(k));
        }
        #[allow(unreachable_code)]
        exe_dir()
    })
    .clone()
}

/// The same question on Linux and on a Mac, where "beside the program" is
/// often nowhere to write.
///
/// A folder someone unpacked and runs out of keeps the portable promise: its
/// settings are the ones sitting beside it. A copy installed by `install.sh`
/// is at `/usr/local/bin/shikisha-server`, which belongs to root, so its things
/// go where a person's things go on this system -- `XDG_DATA_HOME`, and
/// `~/.local/share` when that is not set. On a Mac the program sits inside
/// its signed `.app`, where writing would break the signature, and a person's
/// things go in `~/Library/Application Support`. `SHIKISHA_HOME` overrides
/// all of these, for running several boxes on one machine.
///
/// Taking the environment as an argument so this can be asked what it would
/// answer, rather than only what it answers here.
#[cfg(unix)]
fn unpacked_root(
    beside: &std::path::Path,
    env: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> std::path::PathBuf {
    if let Some(told) = env("SHIKISHA_HOME").filter(|s| !s.is_empty()) {
        return std::path::PathBuf::from(told);
    }
    if beside.join("config").is_dir() || beside.join("config.json").is_file() {
        return beside.to_path_buf();
    }
    // The name each system's own programs go by there: lower case among the
    // dot-folders of Linux, the product's own name among a Mac's
    let name = if cfg!(target_os = "macos") { "SHIKISHA-TERM" } else { "shikisha" };
    match crate::data_home(env) {
        Some(d) => d.join(name),
        // No home to speak of. Beside the program is where it has always been,
        // and a failure to write there is at least a failure in one place
        None => beside.to_path_buf(),
    }
}

/// Search order for the config file. Prefers the new layout (config folder),
/// but also reads the old layout (config.json directly under root). Current-dir-relative paths come last
fn config_candidates() -> Vec<std::path::PathBuf> {
    let root = root_dir();
    vec![
        root.join("config").join("config.json"), // new: the config folder beside the exe
        root.join("config.json"),                // old: directly beside the exe (migration target)
        std::path::PathBuf::from("config/config.json"), // new: relative to current dir
        std::path::PathBuf::from("config.json"),        // old: relative to current dir
    ]
}

/// Move the old layout (config.json / secrets.json directly under root) into the new config folder.
/// Done only once. Not fatal if it fails, since loading still falls back to the old layout
pub fn migrate_legacy_config() {
    let root = root_dir();
    // The folder holding desk definition files is named after the desk, and the
    // desk used to be called something else. Moved rather than read from both
    // places: two folders that mean the same thing is how one of them quietly
    // stops being the one the app looks in
    let (was, now) = (root.join("workspaces"), root.join("desks"));
    if was.is_dir() && !now.exists() {
        let _ = std::fs::rename(&was, &now);
    }
    // The desk that was open last is remembered under the same word, and a
    // start that cannot find it opens the first desk instead of the one the
    // person left
    let (was, now) = (state_path("last-workspace"), state_path("last-desk"));
    if was.is_file() && !now.exists() {
        let _ = std::fs::rename(&was, &now);
    }
    let new_cfg = root.join("config").join("config.json");
    let old_cfg = root.join("config.json");
    if new_cfg.exists() || !old_cfg.exists() {
        return;
    }
    let _ = std::fs::create_dir_all(new_cfg.parent().unwrap());
    // rename if on the same volume; otherwise copy then delete
    if std::fs::rename(&old_cfg, &new_cfg).is_err()
        && std::fs::copy(&old_cfg, &new_cfg).is_ok()
    {
        let _ = std::fs::remove_file(&old_cfg);
    }
    // Move secrets.json alongside it too, if present
    let (old_s, new_s) = (root.join("secrets.json"), root.join("config").join("secrets.json"));
    if old_s.exists() && !new_s.exists()
        && std::fs::rename(&old_s, &new_s).is_err() && std::fs::copy(&old_s, &new_s).is_ok() {
            let _ = std::fs::remove_file(&old_s);
        }
}

/// Which copy of the program this is, on this machine and for this account: a
/// short mark of the folder it runs from. Two copies on one machine each have
/// their own things under it, and the same folder always has the same mark
pub fn install_mark() -> String {
    install_mark_of(&root_dir())
}

fn install_mark_of(root: &std::path::Path) -> String {
    mark_of(&root.to_string_lossy().to_lowercase())
}

/// The mark a copy's state folder is named by. The same as [`install_mark`]
/// where names ignore case; where the case is the name (Linux), two folders
/// spelled apart only by it are two copies, and are not handed one database
fn state_mark_of(root: &std::path::Path) -> String {
    let named = root.to_string_lossy();
    mark_of(&match crate::FOLDERS_IGNORE_CASE {
        true => named.to_lowercase(),
        false => named.into_owned(),
    })
}

fn mark_of(root: &str) -> String {
    use sha2::Digest as _;
    let mut h = sha2::Sha256::new();
    h.update(root.as_bytes());
    h.update(b"\n");
    h.update(std::env::var("USERNAME").unwrap_or_default().to_lowercase().as_bytes());
    h.finalize().iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// Home for state files (ones a human doesn't edit): the databases, the keys,
/// the marks of a run, what was last seen and asked.
///
/// They belong to this machine, never to the program's folder: that folder
/// may be one a cloud drive copies between machines (a copy unpacked into a
/// synced folder is), and two machines running at once would each write the
/// same database through the copying -- which breaks it, or keeps one side's
/// writes and drops the other's -- and would hand each other's keys around.
/// So a copy that runs from a folder of its own keeps them in this machine's
/// folder for a program's things, under its mark. A copy whose whole layout
/// is already there (the Store's, an installed one), or was put somewhere on
/// purpose (`SHIKISHA_HOME`), keeps them in its `data` folder as it always has.
///
/// What the `data` folder held is taken across by the program itself
/// ([`take_over_state`]), once it holds the layout alone; until then every
/// process of the copy goes on with the `data` folder
pub fn state_path(name: &str) -> std::path::PathBuf {
    let p = state_dir();
    let _ = std::fs::create_dir_all(&p);
    p.join(name)
}

/// Where the program that holds the layout settled its state for the rest of
/// its run, by taking it across or by failing to ([`take_over_state`]), or by
/// handing it back before an older version starts ([`give_back_state`]).
/// Other processes of the copy -- a hook, a command, the window of a split
/// run -- look at the folder each time instead
static SETTLED: std::sync::Mutex<Option<std::path::PathBuf>> = std::sync::Mutex::new(None);

/// The folder [`state_path`] names things in
pub fn state_dir() -> std::path::PathBuf {
    if let Some(dir) = SETTLED.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return dir;
    }
    state_dir_of(&root_dir())
}

/// Whether a state folder is one the program finished taking across: the
/// file saying whose it is is written last
fn taken_over(dir: &std::path::Path) -> bool {
    dir.join(STATE_FOR).is_file()
}

/// Takes what the program's `data` folder holds across to this machine's
/// state folder, the first time this copy starts with one, and settles where
/// this process keeps its state for the rest of its run -- the `data` folder
/// still, when taking it across failed, so that no record of this run is
/// split between the two.
///
/// Copied, not moved: the folder may be another machine's as well, and that
/// machine takes its own copy when it first starts this version. Called by
/// the program once it holds the layout alone -- the copy it replaced, or one
/// started by hand beside it, has gone and writes nothing more -- and before
/// it opens anything kept there. A hook or a command run before then keeps to
/// the `data` folder, and writes nothing the copy then misses
pub fn take_over_state() {
    let mut settled = SETTLED.lock().unwrap_or_else(|e| e.into_inner());
    // Once a run: settled is settled, the `data` folder included when taking
    // across failed -- a second try later in the same run would split it
    if settled.is_some() {
        return;
    }
    let root = root_dir();
    let dir = state_home(&root);
    if dir != root.join("data") && !taken_over(&dir) {
        seed_state(&root, &dir);
    }
    *settled = Some(state_dir_of(&root));
}

/// How long what a copy left behind is kept unwritten before it is taken
/// away: the `data` folder once its state was taken across, an old browser
/// store. As long as the record of conversations is kept, so that nothing
/// taken away is anything a copy started later would still have carried over
pub const LEFT_UNUSED: std::time::Duration = std::time::Duration::from_secs(90 * 24 * 60 * 60);

/// When anything at `path` was last written, the folders in it looked into.
/// None when any of it cannot be read: what could not be looked at may be
/// what was written yesterday
pub fn last_written(path: &std::path::Path) -> Option<std::time::SystemTime> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    let mut newest = meta.modified().ok()?;
    if meta.is_dir() {
        for e in std::fs::read_dir(path).ok()? {
            newest = newest.max(last_written(&e.ok()?.path())?);
        }
    }
    Some(newest)
}

/// Whether nothing at `path` was written for [`LEFT_UNUSED`] before `now`
pub fn unused_since_long(path: &std::path::Path, now: std::time::SystemTime) -> bool {
    last_written(path).and_then(|at| now.duration_since(at).ok()).is_some_and(|age| age > LEFT_UNUSED)
}

/// What the program's `data` folder still holds of this machine's state once
/// it was taken across, taken away when nothing in it was written for
/// [`LEFT_UNUSED`].
///
/// Copied across, never moved (see [`take_over_state`]), it stayed for good:
/// in a program folder a cloud drive keeps, carried to every machine. Kept
/// while anything in it is written -- another machine still on a version
/// before the state folder writes there, and takes its own copy from it when
/// it comes to this one -- and taken away all together or not at all. A
/// version handed this machine's state back (`give_back_state`) writes it
/// afresh, and is not raced: the two take turns ([`LEFT_BEHIND`]). The
/// browser's stores in it go with it unless the settings keep a browser in
/// them, however they name the folder. How many entries went
pub fn tidy_left_behind(now: std::time::SystemTime) -> usize {
    let _turn = LEFT_BEHIND.lock().unwrap_or_else(|e| e.into_inner());
    let root = root_dir();
    let data = root.join("data");
    if state_dir() == data || !taken_over(&state_dir()) {
        return 0;
    }
    tidy_data_folder(&data, &[browser_data_dir(), chromium_data_dir()], now)
}

/// Taken by [`tidy_left_behind`] for as long as it looks and takes away,
/// and by [`give_back_state`] as it writes the `data` folder afresh, so
/// that nothing handed back is taken away as it lands
static LEFT_BEHIND: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Whether one of two places holds the other, each as the system resolves it
/// when it can
fn overlaps(a: &std::path::Path, b: &std::path::Path) -> bool {
    let real = |p: &std::path::Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let (a, b) = (real(a), real(b));
    a.starts_with(&b) || b.starts_with(&a)
}

fn tidy_data_folder(data: &std::path::Path, in_use: &[std::path::PathBuf], now: std::time::SystemTime) -> usize {
    const BROWSERS: [&str; 3] = ["webview2", "window-chromium", "chromium"];
    // All of it read, or nothing taken away: what could not be listed may be
    // what was written yesterday
    let Ok(entries) = std::fs::read_dir(data).and_then(|rd| rd.collect::<std::io::Result<Vec<_>>>()) else { return 0 };
    let left: Vec<std::path::PathBuf> = entries
        .into_iter()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let kept_here = STAYS_WITH_THE_PROGRAM.contains(&name.as_str()) && !BROWSERS.contains(&name.as_str());
            !kept_here && !OF_ONE_RUN.contains(&name.as_str()) && !is_a_door(&name)
        })
        .map(|e| e.path())
        .filter(|p| !in_use.iter().any(|u| overlaps(p, u)))
        .collect();
    if left.is_empty() || !left.iter().all(|p| unused_since_long(p, now)) {
        return 0;
    }
    let gone = left.iter().filter(|p| {
        let done = if p.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) };
        done.is_ok()
    }).count();
    crate::append_hook_log(&format!("State: took away {gone} thing(s) the data folder at {} kept from before this machine's state was taken across, unwritten for {} days", data.display(), LEFT_UNUSED.as_secs() / 86_400));
    gone
}


/// Hands this machine's state back to the program's `data` folder, for an
/// older version about to start in this one's place: it knows only the
/// `data` folder, and would otherwise go on from what was there before this
/// version took it across. The state folder is no longer marked as taken
/// across, so this version, started again, takes across what the older one
/// wrote in the meantime. What this process writes from here on goes to the
/// `data` folder as well.
///
/// Asked only once nothing writes to the state any more (as the program
/// starts, or as its run ends). A file held a moment by something else -- a
/// cloud drive's client reading the `data` folder -- is waited for a little;
/// what still fails is said, and the state folder stays the copy's, marked
pub fn give_back_state() -> anyhow::Result<()> {
    let _turn = LEFT_BEHIND.lock().unwrap_or_else(|e| e.into_inner());
    let root = root_dir();
    let (dir, data) = (state_home(&root), root.join("data"));
    if dir == data || !taken_over(&dir) {
        return Ok(());
    }
    let mut tried = 0;
    while let Err(e) = give_back(&dir, &data) {
        tried += 1;
        if tried == 3 {
            return Err(e);
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    *SETTLED.lock().unwrap_or_else(|e| e.into_inner()) = Some(data.clone());
    crate::append_hook_log(&format!("State: handed back to {} for an older version", data.display()));
    Ok(())
}

/// The state folder `dir` copied over the `data` folder, and its mark taken
/// off last. What the `data` folder holds of a machine's state and the state
/// folder does not is taken away first: a database's journal left from
/// before would be read back into the database handed over, and undo it
fn give_back(dir: &std::path::Path, data: &std::path::Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(data)?;
    for e in std::fs::read_dir(data)? {
        let e = e?;
        let name = e.file_name();
        let n = name.to_string_lossy();
        if STAYS_WITH_THE_PROGRAM.contains(&n.as_ref()) || OF_ONE_RUN.contains(&n.as_ref()) || is_a_door(&n) {
            continue;
        }
        if std::fs::symlink_metadata(dir.join(&name)).is_err() {
            remove_entry(&e.path())?;
        }
    }
    for e in std::fs::read_dir(&dir)? {
        let e = e?;
        let name = e.file_name();
        let n = name.to_string_lossy();
        if n == STATE_FOR || OF_ONE_RUN.contains(&n.as_ref()) || is_a_door(&n) {
            continue;
        }
        let to = data.join(&name);
        // What is there already is the older copy of the same thing
        if std::fs::symlink_metadata(&to).is_ok() {
            remove_entry(&to)?;
        }
        crate::files::copy_tree_keeping_links(&e.path(), &to)?;
    }
    std::fs::remove_file(dir.join(STATE_FOR))?;
    Ok(())
}

/// A file, a folder whole, or a link as a link (never what it points at)
fn remove_entry(p: &std::path::Path) -> std::io::Result<()> {
    let m = std::fs::symlink_metadata(p)?;
    if m.is_dir() && !m.file_type().is_symlink() {
        return std::fs::remove_dir_all(p);
    }
    std::fs::remove_file(p).or_else(|_| std::fs::remove_dir(p))
}

/// The state handed back, and the older version then not put in place after
/// all: this run goes on, so it takes the state across again -- the `data`
/// folder is the whole of it, just written -- rather than go on writing a
/// folder a cloud drive may be copying
pub fn take_back_state() {
    *SETTLED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    take_over_state();
}

/// A door a run opened beside its state, which means nothing to another run
fn is_a_door(name: &str) -> bool {
    name.starts_with("api-") && name.ends_with(".sock")
}

/// Where the copy whose program folder is `root` keeps its state on this
/// machine, for this account, as things stand -- this copy or another one:
/// its `data` folder until it has been taken across
pub fn state_dir_of(root: &std::path::Path) -> std::path::PathBuf {
    let dir = state_home(root);
    match taken_over(&dir) {
        true => dir,
        false => root.join("data"),
    }
}

/// Where that copy's state belongs, taken across or not
fn state_home(root: &std::path::Path) -> std::path::PathBuf {
    // Spelled the one way the program's own folder is: a separator on the end
    // or slashes the other way round name the same folder
    let root: std::path::PathBuf = root.components().collect();
    let root = root.as_path();
    let told = cfg!(unix) && std::env::var_os("SHIKISHA_HOME").is_some_and(|s| !s.is_empty());
    state_dir_for(root, crate::machine_data_dir().as_deref(), told, &state_mark_of(root))
}

/// Home for what goes with the program's folder rather than with a machine:
/// the version its settings were last brought up to, the copies of them kept
/// before that, an update being put in place, and a browser store asked to
/// travel with it (`browser_data: "portable"`)
pub fn install_path(name: &str) -> std::path::PathBuf {
    let p = root_dir().join("data");
    let _ = std::fs::create_dir_all(&p);
    p.join(name)
}

/// The names in the program's `data` folder that stay there (see
/// [`install_path`])
const STAYS_WITH_THE_PROGRAM: &[&str] = &["version", "backup", "update", "webview2", "window-chromium", "chromium"];

/// The names in it that were one run's, and mean nothing to the next: the
/// mark that a copy is running, and the folder of commands each run writes
/// anew
const OF_ONE_RUN: &[&str] = &["running.lock", "running.json", "bin"];

/// The file in a copy's state folder that says which program folder it is
/// for, since its name is only a mark
pub const STATE_FOR: &str = "program-folder.txt";

/// Where a copy at `root` keeps its state, `machine` being this machine's
/// folder for a program's things and `told` whether the layout was put
/// where it is on purpose
fn state_dir_for(root: &std::path::Path, machine: Option<&std::path::Path>, told: bool, mark: &str) -> std::path::PathBuf {
    let beside = root.join("data");
    let Some(machine) = machine else { return beside };
    let (r, m) = (crate::folder_key(root), crate::folder_key(machine));
    if told || r == m || r.starts_with(&format!("{m}/")) {
        return beside;
    }
    machine.join("ShikishaTerm").join("state").join(mark)
}

/// Where a file named as `<program folder>/data/<name>` is now, for a name
/// that moved to the state folder: what a script was told to point at before
/// is still found
pub fn moved_state(written: &std::path::Path) -> Option<std::path::PathBuf> {
    let name = written.file_name()?.to_str()?;
    let data = written.parent()?;
    if data.file_name()? != "data" || STAYS_WITH_THE_PROGRAM.contains(&name) {
        return None;
    }
    let now = state_dir_of(data.parent()?).join(name);
    (now != written).then_some(now)
}

/// What the program's `data` folder holds is copied into a folder beside
/// `dir`, and that folder becomes `dir` in one rename -- so two processes of
/// the copy starting at once never both copy into it, and one stopped partway
/// leaves nothing that looks finished. Anything that could not be copied
/// leaves the copy on its `data` folder for this run, to try again next start:
/// half the records taken across is records lost
fn seed_state(root: &std::path::Path, dir: &std::path::Path) {
    let Some(parent) = dir.parent() else { return };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    let fresh = parent.join(format!(
        ".{}-{}",
        dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        crate::random_hex(6)
    ));
    if std::fs::create_dir(&fresh).is_err() {
        return;
    }
    let old = root.join("data");
    let copied = copy_state(&old, &fresh).and_then(|n| {
        std::fs::write(fresh.join(STATE_FOR), root.display().to_string()).map_err(|e| format!("{STATE_FOR}: {e}"))?;
        Ok(n)
    });
    let copied = match copied {
        Ok(n) => n,
        Err(why) => {
            crate::append_hook_log(&format!("State: still kept in {} this run; taking it to {} failed at {why}", old.display(), dir.display()));
            let _ = std::fs::remove_dir_all(&fresh);
            return;
        }
    };
    // A folder there that is not marked is no copy's: one stopped before it
    // was marked, or one handed back to an older version. The `data` folder
    // is what every process used meanwhile, so it is the one taken across
    let aside = (dir.exists() && !taken_over(dir)).then(|| parent.join(format!(".unfinished-{}", crate::random_hex(6))));
    if let Some(aside) = &aside {
        let _ = std::fs::rename(dir, aside);
    }
    match std::fs::rename(&fresh, dir) {
        Ok(()) => {
            crate::append_hook_log(&format!("State: kept in {} from now on ({copied} taken from {})", dir.display(), old.display()));
            if let Some(aside) = &aside {
                let _ = std::fs::remove_dir_all(aside);
            }
        }
        // Another process of this copy got there first, and its folder is the one
        Err(_) => {
            let _ = std::fs::remove_dir_all(&fresh);
        }
    }
}

/// What the `data` folder holds that is a machine's state, copied into
/// `to`, and how many entries that was. A `data` folder that is not there is
/// nothing to copy; one that cannot be read is a failure, not an empty one
fn copy_state(old: &std::path::Path, to: &std::path::Path) -> Result<usize, String> {
    let entries = match std::fs::read_dir(old) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(format!("{}: {e}", old.display())),
    };
    let mut copied = 0;
    for e in entries {
        let e = e.map_err(|e| format!("{}: {e}", old.display()))?;
        let name = e.file_name();
        let n = name.to_string_lossy();
        if OF_ONE_RUN.contains(&n.as_ref()) || is_a_door(&n) || STAYS_WITH_THE_PROGRAM.contains(&n.as_ref()) {
            continue;
        }
        crate::files::copy_tree_keeping_links(&e.path(), &to.join(&name)).map_err(|err| format!("{n}: {err}"))?;
        copied += 1;
    }
    Ok(copied)
}

/// Home for logs. Pinned to the root's logs folder rather than the current directory
/// (if the log destination changed depending on how the app was launched, crash records would get lost)
pub fn logs_dir() -> std::path::PathBuf {
    let p = root_dir().join("logs");
    let _ = std::fs::create_dir_all(&p);
    p
}

/// Home for the id of the last-open desk (a file from before ids were kept holds its name).
///
/// Not written back into config.json -- that would interrupt a user mid-edit,
/// and the change-watcher would react to its own write and trigger a reload
fn last_desk_path() -> std::path::PathBuf {
    state_path("last-desk")
}

/// Id of the last-open desk, or the name an older version wrote
pub fn load_last_desk() -> Option<String> {
    let s = std::fs::read_to_string(last_desk_path()).ok()?;
    let s = s.trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// Remember who the currently open desk is (its uid). Fails silently if it
/// can't (being unable to remember it is no reason for things to stop working)
pub fn save_last_desk(id: &str) {
    let _ = crate::crypto::write_atomic(&last_desk_path(), id);
}

/// Write one appearance value back into the settings file, leaving the rest of
/// it exactly as the person wrote it.
///
/// Read-modify-write on the parsed JSON rather than serialising our own idea of
/// the config: a settings file is a person's own document, with their key order
/// and anything we do not know about still in it. Rewriting it wholesale to
/// record a font size would be a poor trade.
/// Add a tab to one desk and write the settings back.
///
/// The reopen the Vault performs: a resumed conversation becomes a real tab in
/// the desk, the way dragging a past session into a desk makes it a
/// member of it. Read-modify-write on the parsed JSON, like every other change
/// here, so the person's own file keeps its shape and its order -- the new tab
/// simply lands at the end of the desk it was reopened into.
///
/// Returns whether it was written. A desk that has vanished since the
/// page listed it is a false rather than a new tab in the wrong place.
pub fn append_tab(desk: &str, tab: serde_json::Value, cwd: Option<&Path>) -> bool {
    append_tab_at(&config_file_path(), desk, tab, cwd)
}

/// The same, into the folder at `cwd` on the machine `host` names (see
/// `folder_at_on`)
pub fn append_tab_on(desk: &str, tab: serde_json::Value, cwd: Option<&Path>, host: Option<&str>) -> bool {
    append_tab_at_on(&config_file_path(), desk, tab, cwd, host)
}

/// The same, told which settings file to write. Split out so it can be checked
/// against a file of its own rather than against whatever this machine has
pub fn append_tab_at(
    path: &Path,
    desk: &str,
    tab: serde_json::Value,
    cwd: Option<&Path>,
) -> bool {
    append_tab_at_on(path, desk, tab, cwd, None)
}

fn append_tab_at_on(
    path: &Path,
    desk: &str,
    tab: serde_json::Value,
    cwd: Option<&Path>,
    host: Option<&str>,
) -> bool {
    match add_tab_at(path, desk, tab, cwd, host, NewFolder::Allowed) {
        Ok(_) => true,
        Err(e) => {
            crate::append_hook_log(&format!("could not add a tab: {e}"));
            false
        }
    }
}

/// Whether adding a tab may also start a folder the desk does not have yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewFolder {
    /// The Vault's reopen: a conversation had somewhere this desk has never
    /// worked comes back as a new folder there
    Allowed,
    /// Automation's `open_tab`: a folder is somewhere the person chose to
    /// work, and a script naming a path is not that choice
    Refused,
}

/// Add a tab to one desk, into the folder at `cwd` on the machine `host`
/// names (see `folder_at_on`), and answer the automation name it went in
/// under.
///
/// Every road that adds a tab to the settings comes through here, so this is
/// the one place that settles its name: one written on the line is kept, and
/// one left out is drawn (`name_new_tabs`). A written one already taken on
/// this desk is refused rather than written. Reading the file back would
/// otherwise move it aside to `-2` (`settle_tab_ids`), and whoever asked for
/// it would go on sending work to the tab that had the name first.
pub fn add_tab_at(
    path: &Path,
    desk: &str,
    tab: serde_json::Value,
    cwd: Option<&Path>,
    host: Option<&str>,
    new_folder: NewFolder,
) -> std::result::Result<String, String> {
    add_tab_with_uid_at(path, desk, tab, cwd, host, new_folder).map(|(id, _)| id)
}

/// [`add_tab_at`], answering who the tab is as well as what it is called:
/// for what keeps something about it from the moment it is made, before the
/// settings are read again (a job that opened it)
/// Take out every tab written with the key `mark` -- with the value `value`,
/// or with any value when that is `None` -- wherever in the settings it was
/// written, and say how many went. `folder` (a path and a machine's name)
/// takes out any marked tab in that folder as well, whatever its value: one
/// put there for an earlier step and used again by this one. For a tab the app put on the desk for a
/// while (a sign-in's), which is not anybody's to keep: taken out when its
/// work is done, and at the next start if the app was gone before that
pub fn drop_marked_tabs_at(path: &Path, mark: &str, value: Option<&str>, folder: Option<(&str, &str)>) -> Result<usize> {
    fn walk(v: &mut serde_json::Value, mark: &str, value: Option<&str>, folder: Option<(&str, &str)>, inside: bool) -> usize {
        let mut gone = 0;
        match v {
            serde_json::Value::Object(map) => {
                // Whether this is the folder named, or a tab inside it
                let here = inside
                    || folder.is_some_and(|(cwd, host)| {
                        map.get("cwd").and_then(|c| c.as_str()) == Some(cwd) && map.get("host").and_then(|h| h.as_str()) == Some(host)
                    });
                // A folder's tabs, and a tab's own children
                for list in ["tabs", "children"] {
                    if let Some(serde_json::Value::Array(tabs)) = map.get_mut(list) {
                        let before = tabs.len();
                        tabs.retain(|t| match (t.get(mark), value) {
                            (None, _) => true,
                            (Some(_), _) if here => false,
                            (Some(_), None) => false,
                            (Some(v), Some(want)) => v.as_str() != Some(want),
                        });
                        gone += before - tabs.len();
                    }
                }
                for child in map.values_mut() {
                    gone += walk(child, mark, value, folder, here);
                }
            }
            serde_json::Value::Array(list) => {
                for child in list {
                    gone += walk(child, mark, value, folder, inside);
                }
            }
            _ => {}
        }
        gone
    }
    let Ok(text) = std::fs::read_to_string(path) else { return Ok(0) };
    let mut doc: serde_json::Value = serde_json::from_str(without_bom(&text))?;
    let gone = walk(&mut doc, mark, value, folder, false);
    if gone > 0 {
        crate::crypto::write_atomic(path, &serde_json::to_string_pretty(&doc)?)?;
    }
    Ok(gone)
}

/// Take the key `mark` off every tab written with it, and say how many had
/// it. For a mark that means something only while the app runs (which window
/// a tab was made for): at the next start the tab is a tab like any other
pub fn strip_marks_at(path: &Path, mark: &str) -> Result<usize> {
    fn walk(v: &mut serde_json::Value, mark: &str) -> usize {
        match v {
            serde_json::Value::Object(map) => {
                let mut gone = 0;
                for list in ["tabs", "children"] {
                    if let Some(serde_json::Value::Array(tabs)) = map.get_mut(list) {
                        gone += tabs.iter_mut().filter_map(|t| t.as_object_mut()).filter_map(|t| t.remove(mark)).count();
                    }
                }
                gone + map.values_mut().map(|child| walk(child, mark)).sum::<usize>()
            }
            serde_json::Value::Array(list) => list.iter_mut().map(|child| walk(child, mark)).sum(),
            _ => 0,
        }
    }
    let Ok(text) = std::fs::read_to_string(path) else { return Ok(0) };
    let mut doc: serde_json::Value = serde_json::from_str(without_bom(&text))?;
    let gone = walk(&mut doc, mark);
    if gone > 0 {
        crate::crypto::write_atomic(path, &serde_json::to_string_pretty(&doc)?)?;
    }
    Ok(gone)
}

pub fn add_tab_with_uid_at(
    path: &Path,
    desk: &str,
    tab: serde_json::Value,
    cwd: Option<&Path>,
    host: Option<&str>,
    new_folder: NewFolder,
) -> std::result::Result<(String, String), String> {
    use crate::i18n::{t, tp};
    let text = std::fs::read_to_string(path).unwrap_or_else(|_| "{}".into());
    let mut doc = serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}'))
        .map_err(|_| t("err.tab_add.unreadable"))?;
    // A desk copied by hand is told from the one it copies, as reading
    // tells it, and written down so with the new tab
    settle_doc_copies(&mut doc);
    let holder = doc
        .get_mut("desks")
        .and_then(|w| w.as_array_mut())
        .and_then(|list| list.iter_mut().find(|w| desk_is(w, desk)))
        .ok_or_else(|| tp("err.tab_add.no_desk", &[("desk", desk)]))?;
    ensure_folders(holder);
    let destination = folder_at_on(holder, cwd, host);
    if new_folder == NewFolder::Refused && (cwd.is_none() || destination.is_none()) {
        let at = cwd.map(|c| c.display().to_string()).unwrap_or_default();
        return Err(tp("err.tab_add.no_folder", &[("folder", &at)]));
    }
    if destination.is_some_and(|i| holder["folders"][i]["parked"].as_bool() == Some(true)) {
        let at = cwd.map(|c| c.display().to_string()).unwrap_or_default();
        return Err(tp("err.tab_add.archived", &[("folder", &at)]));
    }
    let mut used = tab_ids_in(holder);
    let written = tab
        .get("id")
        .and_then(|i| i.as_str())
        .map(str::trim)
        .filter(|i| !i.is_empty())
        .map(str::to_string);
    if let Some(id) = &written
        && used.contains(id)
    {
        return Err(tp("err.tab_add.taken", &[("id", id)]));
    }
    let mut tab = tab;
    // A tab added is a new tab, whoever asks for it: a uid in what was
    // handed over would make it somebody else, with their records
    without_uids(&mut tab);
    name_new_tabs(&mut tab, &mut used);
    let id = tab
        .get("id")
        .and_then(|i| i.as_str())
        .map(str::to_string)
        .ok_or_else(|| t("err.tab_add.no_command"))?;
    let uid = tab.get("uid").and_then(|u| u.as_str()).unwrap_or_default().to_string();
    let folders = holder["folders"].as_array_mut().expect("ensured above");
    let at = destination.unwrap_or_else(|| {
        let mut folder = serde_json::json!({"tabs": []});
        if let Some(cwd) = cwd { folder["cwd"] = serde_json::json!(cwd.display().to_string()); }
        if let Some(host) = host { folder["host"] = serde_json::json!(host); }
        folders.push(folder);
        folders.len() - 1
    });
    folders[at]["tabs"].as_array_mut().expect("tabs is an array").push(tab);
    let out = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
    crate::crypto::write_atomic(path, &out).map_err(|e| e.to_string())?;
    Ok((id, uid))
}

/// Put one key on the tab with this automation name, wherever in the settings
/// that tab was written, and say whether it was found.
///
/// Recursive because tabs nest: a desk holds working folders, a folder
/// holds tabs, and a tab holds children. Written as one walk over anything
/// called "tabs" rather than as a list of the places to look, because such a
/// list falls behind -- one that knew the flat `tabs` and a desk's own, and
/// not the working folder every tab made today lands in, wrote nothing at all.
///
/// The tab is found by its automation name only, the same as everywhere else
/// (see `hooks::TabKey`): matching the name on screen as well would let a key
/// land on a stranger that happens to be *called* what this one is *addressed* as
///
/// `None` takes the key away rather than writing an empty one: a key with
/// nothing in it is a question somebody opening the file would have to answer
/// for themselves.
fn write_on_tab(
    v: &mut serde_json::Value,
    tab_name: &str,
    key: &str,
    value: Option<&serde_json::Value>,
    written: &mut bool,
) {
    match v {
        serde_json::Value::Array(list) => {
            for item in list {
                write_on_tab(item, tab_name, key, value, written);
            }
        }
        serde_json::Value::Object(obj) => {
            let named =
                obj.get("id").and_then(|v| v.as_str()).map(str::trim) == Some(tab_name);
            if named {
                match value {
                    Some(t) => {
                        obj.insert(key.into(), t.clone());
                    }
                    None => {
                        obj.shift_remove(key);
                    }
                }
                *written = true;
            }
            for (k, child) in obj.iter_mut() {
                if matches!(k.as_str(), "tabs" | "children" | "folders" | "desks") {
                    write_on_tab(child, tab_name, key, value, written);
                }
            }
        }
        _ => {}
    }
}

/// Where a git account was chosen from: a git tab, by the name the board knows
/// it by, or the column beside a folder, which chooses for that folder's project
pub enum GitChoiceAt<'a> {
    Tab(&'a str),
    Folder(&'a Path),
}

/// Write down which git account a git tab or a project uses. Empty clears it.
///
/// A folder whose repository has no project written down yet gets one now,
/// named after its own checkout and pointed at it, which is what the settings
/// screen does the first time anything about such a project is changed.
/// Read-modify-write on the parsed JSON, like every other change here. Returns
/// whether it was written
pub fn save_git_account(desk_id: &str, at: GitChoiceAt, account: &str) -> bool {
    let Some(cfg) = load() else { return false };
    let (desks, _) = cfg.resolve_desks();
    let Some(resolved) = desks.iter().position(|d| d.id == desk_id) else {
        return false;
    };
    let path = config_file_path();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| "{}".into());
    let Ok(mut doc) = serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}'))
    else {
        crate::append_hook_log("could not record the git account: settings are not readable");
        return false;
    };
    if !write_git_choice(&mut doc, &desks[resolved], at, account) {
        return false;
    }
    match serde_json::to_string_pretty(&doc) {
        Ok(out) => crate::crypto::write_atomic(&path, &out).is_ok(),
        Err(_) => false,
    }
}

fn set_or_clear(obj: &mut serde_json::Map<String, serde_json::Value>, key: &str, value: &str) {
    match value.trim() {
        "" => {
            obj.shift_remove(key);
        }
        v => {
            obj.insert(key.into(), serde_json::Value::String(v.to_string()));
        }
    }
}

/// The same, on a parsed settings file, for the desk `desk` as it was read
fn write_git_choice(doc: &mut serde_json::Value, desk: &Desk, at: GitChoiceAt, account: &str) -> bool {
    type Obj = serde_json::Map<String, serde_json::Value>;
    // Where tabs are written: in the folders, in a tab's children, or -- the
    // older way -- straight on the desk
    const HOLDS_TABS: [&str; 3] = ["folders", "tabs", "children"];
    fn names(obj: &Obj, key: &str, by: &str) -> bool {
        obj.get(by).and_then(|n| n.as_str()).map(str::trim) == Some(key) && obj.get("command").is_some()
    }
    fn has(v: &serde_json::Value, key: &str, by: &str) -> bool {
        match v {
            serde_json::Value::Array(list) => list.iter().any(|i| has(i, key, by)),
            serde_json::Value::Object(obj) => {
                names(obj, key, by)
                    || obj.iter().any(|(k, child)| HOLDS_TABS.contains(&k.as_str()) && has(child, key, by))
            }
            _ => false,
        }
    }
    fn find<'a>(v: &'a mut serde_json::Value, key: &str, by: &str) -> Option<&'a mut Obj> {
        if v.as_object().is_some_and(|obj| names(obj, key, by)) {
            return v.as_object_mut();
        }
        match v {
            serde_json::Value::Array(list) => list.iter_mut().find_map(|i| find(i, key, by)),
            serde_json::Value::Object(obj) => obj
                .iter_mut()
                .filter(|(k, _)| HOLDS_TABS.contains(&k.as_str()))
                .find_map(|(_, child)| find(child, key, by)),
            _ => None,
        }
    }
    let Some(entry) = desk_entry_mut(doc, &desk.id) else {
        return false;
    };
    match at {
        GitChoiceAt::Tab(key) => {
            // By automation name first, then by the name on screen, which is
            // what a git tab with no id is known by
            let by = match entry.iter().any(|(k, v)| HOLDS_TABS.contains(&k.as_str()) && has(v, key, "id")) {
                true => "id",
                false => "name",
            };
            let tab = entry
                .iter_mut()
                .filter(|(k, _)| HOLDS_TABS.contains(&k.as_str()))
                .find_map(|(_, v)| find(v, key, by));
            match tab {
                Some(tab) => {
                    set_or_clear(tab, "git_account", account);
                    true
                }
                None => false,
            }
        }
        GitChoiceAt::Folder(cwd) => {
            // Nothing to take away from a project that is not written down yet
            if account.trim().is_empty() && desk.project_of(cwd).is_none() {
                return true;
            }
            match project_entry_mut(entry, desk, cwd) {
                Some(written) => {
                    set_or_clear(written, "git_account", account);
                    true
                }
                None => false,
            }
        }
    }
}

/// The written entry of the project a folder belongs to, on a desk's entry.
///
/// A repository with no project written down yet gets one, named after its own
/// checkout, the way the settings screen makes one. None when the folder is no
/// repository, or its project is known but missing from the file
fn project_entry_mut<'a>(
    entry: &'a mut serde_json::Map<String, serde_json::Value>,
    desk: &Desk,
    cwd: &Path,
) -> Option<&'a mut serde_json::Map<String, serde_json::Value>> {
    let projects = entry
        .entry("projects")
        .or_insert_with(|| serde_json::Value::Array(Vec::new()))
        .as_array_mut()?;
    let name = match desk.project_of(cwd) {
        Some(p) => p.name.clone(),
        None => {
            let main = crate::repo::main_checkout(cwd)?;
            let base = main
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| "project".into());
            let taken = |n: &str| desk.projects.iter().any(|p| p.name == n);
            let name = match taken(&base) {
                false => base,
                true => (2..).map(|i| format!("{base} {i}")).find(|n| !taken(n)).expect("endless"),
            };
            projects.push(serde_json::json!({
                "name": name,
                "at": main.display().to_string().replace('\\', "/"),
            }));
            name
        }
    };
    projects
        .iter_mut()
        .find(|x| x.get("name").and_then(|n| n.as_str()) == Some(name.as_str()))
        .and_then(|x| x.as_object_mut())
}

/// How one place inside what comes along reaches a new worktree, chosen for
/// that place (see `crate::inside`). An empty `how` takes its rule away
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BringPlace {
    /// Written the way an ignore line is
    pub path: String,
    pub how: String,
}

/// How the things one line of an ignore file makes git ignore reach a new
/// worktree, chosen for that line as a whole
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BringChoice {
    /// The ignore file, as git names it (`.gitignore` is the project's own)
    pub source: String,
    pub pattern: String,
    /// `copy`, `replace`, `link` or `skip`
    pub how: String,
}

/// Write down, as the project's own, how each of these lines comes along.
///
/// What the worktree dialog does when a person chooses by line: the next
/// worktree of the project starts from these, the same as if they had been
/// chosen in the settings. A line's replacements are kept -- only how it
/// comes along is chosen here. Read-modify-write on the parsed JSON, like
/// every other change here. Returns whether it was written
pub fn save_bring_choices(desk_id: &str, cwd: &Path, choices: &[BringChoice], places: &[BringPlace]) -> bool {
    let Some(cfg) = load() else { return false };
    let (desks, _) = cfg.resolve_desks();
    let Some(desk) = desks.iter().find(|d| d.id == desk_id) else {
        return false;
    };
    let path = config_file_path();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| "{}".into());
    let Ok(mut doc) = serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}'))
    else {
        crate::append_hook_log("could not record how lines come along: settings are not readable");
        return false;
    };
    if !write_bring_choices(&mut doc, desk, cwd, choices, places) {
        return false;
    }
    match serde_json::to_string_pretty(&doc) {
        Ok(out) => crate::crypto::write_atomic(&path, &out).is_ok(),
        Err(_) => false,
    }
}

/// The same, on a parsed settings file, for the desk `desk` as it was read
fn write_bring_choices(doc: &mut serde_json::Value, desk: &Desk, cwd: &Path, choices: &[BringChoice], places: &[BringPlace]) -> bool {
    let Some(entry) = desk_entry_mut(doc, &desk.id) else {
        return false;
    };
    let Some(project) = project_entry_mut(entry, desk, cwd) else {
        return false;
    };
    let rules = project
        .entry("bring")
        .or_insert_with(|| serde_json::Value::Array(Vec::new()));
    let Some(rules) = rules.as_array_mut() else { return false };
    for c in choices.iter().filter(|c| crate::worktree::HOWS.contains(&c.how.as_str())) {
        let found = rules.iter_mut().filter_map(|r| r.as_object_mut()).find(|r| {
            let rule: BringRule = serde_json::from_value(serde_json::Value::Object((*r).clone())).unwrap_or_default();
            rule.is_for(&c.source, &c.pattern)
        });
        match found {
            Some(rule) => {
                rule.insert("how".into(), serde_json::Value::String(c.how.clone()));
                if c.how != "replace" {
                    rule.shift_remove("replace");
                }
            }
            None => {
                let mut rule = serde_json::json!({ "pattern": c.pattern, "how": c.how });
                // The project's own file is what a rule with no source means
                if c.source != ".gitignore" {
                    rule["source"] = serde_json::Value::String(c.source.clone());
                }
                rules.push(rule);
            }
        }
    }
    // A place inside: its rule changed in place, taken away when the how is
    // empty, or written after the others -- after, because a later rule for
    // the same place is the one that counts
    for c in places {
        let place = c.path.trim();
        let same = |r: &serde_json::Value| r.get("path").and_then(|p| p.as_str()).is_some_and(|p| p.trim() == place);
        if !crate::worktree::HOWS.contains(&c.how.as_str()) {
            rules.retain(|r| !same(r));
            continue;
        }
        match rules.iter_mut().filter(|r| same(r)).last().and_then(|r| r.as_object_mut()) {
            Some(rule) => {
                rule.insert("how".into(), serde_json::Value::String(c.how.clone()));
                if c.how != "replace" {
                    rule.shift_remove("replace");
                }
            }
            None => rules.push(serde_json::json!({ "path": place, "how": c.how })),
        }
    }
    true
}

/// Write down how a split row is divided, beside the row itself.
///
/// Read-modify-write on the parsed JSON, like every other change here, so the
/// person's own file keeps its shape and its order: the row is found by the
/// name automation calls it, wherever in the file it was written (see
/// `write_on_tab`). `None`
/// takes the division away, which is what a split reduced to one pane is --
/// and an empty key left in somebody's file is a question they would have to
/// answer for themselves.
pub fn save_tab_panes(tab_name: &str, panes: Option<&crate::layout::Kept>) -> bool {
    let value = match panes.map(serde_json::to_value) {
        Some(Ok(v)) => Some(v),
        Some(Err(_)) => return false,
        None => None,
    };
    let path = config_file_path();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| "{}".into());
    let Ok(mut doc) = serde_json::from_str::<serde_json::Value>(without_bom(&text)) else {
        crate::append_hook_log("could not record the split: settings are not readable");
        return false;
    };
    let mut written = false;
    write_on_tab(&mut doc, tab_name, "panes", value.as_ref(), &mut written);
    if !written {
        return false;
    }
    match serde_json::to_string_pretty(&doc) {
        Ok(out) => crate::crypto::write_atomic(&path, &out).is_ok(),
        Err(_) => false,
    }
}

pub fn save_appearance(key: &str, value: serde_json::Value) {
    save_setting(&["appearance", key], value);
}

/// The Assistant AI as the settings file has it written, whether or not the
/// file counts as settings yet. On a first start the setup writes this before
/// any folder exists, and [`load`] does not read a file with no folders
pub fn assistant_written() -> String {
    std::fs::read_to_string(config_file_path())
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(without_bom(&t)).ok())
        .and_then(|v| v.get("ai_engine").and_then(|a| a.as_str()).map(str::to_string))
        .unwrap_or_default()
}

/// Record one setting back into the settings file, leaving every other line of
/// it as the person wrote it. `at` is the nesting, outermost first.
///
/// This is for the settings a person changes by *using* the app rather than by
/// editing it -- the terminal's zoom, the width of the tab bar. They belong in
/// the same file as everything else, or they would not survive the next start,
/// and there would be two places to look for one answer.
pub fn save_setting(at: &[&str], value: serde_json::Value) {
    let path = config_file_path();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| "{}".into());
    let Ok(mut doc) = serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}'))
    else {
        // A file we cannot read is not one to rewrite. The change stays for
        // this run and the person keeps their settings
        crate::append_hook_log(&format!(
            "could not record {}: settings are not readable",
            at.join(".")
        ));
        return;
    };
    if !doc.is_object() {
        doc = serde_json::json!({});
    }
    let mut node = &mut doc;
    for key in at {
        node = &mut node[key];
    }
    *node = value;
    if let Ok(out) = serde_json::to_string_pretty(&doc) {
        let _ = crate::crypto::write_atomic(&path, &out);
    }
}

/// Record that sending `kind` to the AI `row` was agreed to (see
/// [`Config::agreed`]): the answer given in place, written where the
/// settings screen writes its tick. What was agreed before stays agreed.
/// Answers whether it was written
/// The answers [`Config::agent_hooks`] holds
pub const HOOK_ON: &str = "on";
pub const HOOK_OFF: &str = "off";

/// Write the person's answer about one CLI's hook into the settings file,
/// leaving the rest of it as they wrote it. Returns whether it was written
pub fn save_agent_hook(cli: &str, on: bool) -> bool {
    let _one_at_a_time = writing_answers();
    save_agent_hook_at(&config_file_path(), cli, on)
}

fn save_agent_hook_at(path: &Path, cli: &str, on: bool) -> bool {
    let cli = cli.trim();
    if cli.is_empty() {
        return false;
    }
    let text = std::fs::read_to_string(path).unwrap_or_else(|_| "{}".into());
    let Ok(mut doc) = serde_json::from_str::<serde_json::Value>(without_bom(&text)) else {
        crate::append_hook_log("could not record the answer about a hook: settings are not readable");
        return false;
    };
    if !doc.is_object() {
        doc = serde_json::json!({});
    }
    if !doc["agent_hooks"].is_object() {
        doc["agent_hooks"] = serde_json::json!({});
    }
    doc["agent_hooks"][cli] = serde_json::json!(if on { HOOK_ON } else { HOOK_OFF });
    match serde_json::to_string_pretty(&doc) {
        Ok(out) => crate::crypto::write_atomic(path, &out).is_ok(),
        Err(_) => false,
    }
}

/// Write the person's answer about writing one CLI's yes for new worktrees
/// into the settings file ([`Config::worktree_trust`]), leaving the rest of
/// it as they wrote it. Returns whether it was written
pub fn save_worktree_trust(cli: &str, on: bool) -> bool {
    let _one_at_a_time = writing_answers();
    save_worktree_trust_at(&config_file_path(), cli, on)
}

/// Held while the settings file is read, changed and written by anything
/// that writes the answers given on the board or by a card's own button --
/// and by the settings page's save, which keeps those answers as the file
/// has them -- so neither writes over the other's
pub fn writing_answers() -> std::sync::MutexGuard<'static, ()> {
    static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    WRITING.lock().unwrap_or_else(|e| e.into_inner())
}

fn save_worktree_trust_at(path: &Path, cli: &str, on: bool) -> bool {
    let cli = cli.trim();
    if cli.is_empty() {
        return false;
    }
    let text = std::fs::read_to_string(path).unwrap_or_else(|_| "{}".into());
    let Ok(mut doc) = serde_json::from_str::<serde_json::Value>(without_bom(&text)) else {
        crate::append_hook_log("could not record the answer about worktree trust: settings are not readable");
        return false;
    };
    if !doc.is_object() {
        doc = serde_json::json!({});
    }
    if !doc["worktree_trust"].is_object() {
        doc["worktree_trust"] = serde_json::json!({});
    }
    doc["worktree_trust"][cli] = serde_json::json!(if on { crate::aitrust::ON } else { crate::aitrust::OFF });
    match serde_json::to_string_pretty(&doc) {
        Ok(out) => crate::crypto::write_atomic(path, &out).is_ok(),
        Err(_) => false,
    }
}

/// Write the person's answer about one CLI's hook on another machine into
/// the settings file ([`Config::far_hooks`]), leaving the rest of it as they
/// wrote it. Returns whether it was written
pub fn save_far_hook(host: &str, cli: &str, on: bool) -> bool {
    save_far_hook_at(&config_file_path(), host, cli, on)
}

fn save_far_hook_at(path: &Path, host: &str, cli: &str, on: bool) -> bool {
    let (host, cli) = (host.trim(), cli.trim());
    if host.is_empty() || cli.is_empty() {
        return false;
    }
    let text = std::fs::read_to_string(path).unwrap_or_else(|_| "{}".into());
    let Ok(mut doc) = serde_json::from_str::<serde_json::Value>(without_bom(&text)) else {
        crate::append_hook_log("could not record the answer about a hook on another machine: settings are not readable");
        return false;
    };
    if !doc.is_object() {
        doc = serde_json::json!({});
    }
    if !doc["far_hooks"].is_object() {
        doc["far_hooks"] = serde_json::json!({});
    }
    if !doc["far_hooks"][host].is_object() {
        doc["far_hooks"][host] = serde_json::json!({});
    }
    doc["far_hooks"][host][cli] = serde_json::json!(if on { HOOK_ON } else { HOOK_OFF });
    match serde_json::to_string_pretty(&doc) {
        Ok(out) => crate::crypto::write_atomic(path, &out).is_ok(),
        Err(_) => false,
    }
}

/// The person's answer about the SHIKISHA bridge on the machine `host` (its
/// entry's name): on the list of machines agreed to ([`Config::bridges`]),
/// or on the list of those it was declined for ([`Config::bridges_declined`])
/// -- never both -- leaving the rest of the settings as they wrote it.
/// Returns whether it was written
pub fn save_bridge(host: &str, on: bool) -> bool {
    save_bridge_at(&config_file_path(), host, on)
}

fn save_bridge_at(path: &Path, host: &str, on: bool) -> bool {
    let host = host.trim();
    if host.is_empty() {
        return false;
    }
    let text = std::fs::read_to_string(path).unwrap_or_else(|_| "{}".into());
    let Ok(mut doc) = serde_json::from_str::<serde_json::Value>(without_bom(&text)) else {
        crate::append_hook_log("could not record the answer about the bridge: settings are not readable");
        return false;
    };
    if !doc.is_object() {
        doc = serde_json::json!({});
    }
    for (key, has) in [("bridges", on), ("bridges_declined", !on)] {
        let mut list: Vec<String> = doc[key]
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_str()).map(str::to_string).collect())
            .unwrap_or_default();
        list.retain(|b| b != host);
        if has {
            list.push(host.to_string());
        }
        match list.is_empty() {
            true => {
                if let Some(o) = doc.as_object_mut() {
                    o.remove(key);
                }
            }
            false => doc[key] = serde_json::json!(list),
        }
    }
    match serde_json::to_string_pretty(&doc) {
        Ok(out) => crate::crypto::write_atomic(path, &out).is_ok(),
        Err(_) => false,
    }
}

pub fn save_agreed(row: &str, kind: &str) -> bool {
    save_agreed_at(&config_file_path(), row, kind)
}

fn save_agreed_at(path: &Path, row: &str, kind: &str) -> bool {
    let row = row.trim();
    if row.is_empty() || !CONSENT_KINDS.contains(&kind) {
        return false;
    }
    let text = std::fs::read_to_string(path).unwrap_or_else(|_| "{}".into());
    let Ok(mut doc) = serde_json::from_str::<serde_json::Value>(without_bom(&text)) else {
        crate::append_hook_log("could not record an agreement: settings are not readable");
        return false;
    };
    if !doc.is_object() {
        doc = serde_json::json!({});
    }
    let kinds = &mut doc["agreed"][row];
    if !kinds.is_array() {
        *kinds = serde_json::json!([]);
    }
    let list = kinds.as_array_mut().expect("just made an array");
    if !list.iter().any(|k| k.as_str() == Some(kind)) {
        list.push(serde_json::json!(kind));
    }
    match serde_json::to_string_pretty(&doc) {
        Ok(out) => crate::crypto::write_atomic(path, &out).is_ok(),
        Err(_) => false,
    }
}

/// The desk the first-start setup makes, so work has a desk to go into from
/// the first folder on -- rather than a list of loose folders that only reads
/// as a desk called DEFAULT. Given `accounts` as its git accounts.
///
/// Only into settings with nothing to be sorted into it yet: no desks, and no
/// folders or tabs written the older way, which a list of desks would hide.
/// Returns whether it was written
pub fn make_first_desk(name: &str, accounts: &[GitAccountSpec]) -> bool {
    make_first_desk_at(&config_file_path(), name, accounts)
}

fn make_first_desk_at(path: &Path, name: &str, accounts: &[GitAccountSpec]) -> bool {
    let text = std::fs::read_to_string(path).unwrap_or_else(|_| "{}".into());
    let Ok(mut doc) = serde_json::from_str::<serde_json::Value>(without_bom(&text)) else {
        // A file that cannot be read is somebody's settings halfway through an
        // edit; writing a desk over it would throw the rest away
        return false;
    };
    if !doc.is_object() {
        doc = serde_json::json!({});
    }
    let has = |key: &str| doc.get(key).and_then(|v| v.as_array()).is_some_and(|a| !a.is_empty());
    if has("desks") || has("folders") || has("tabs") {
        return false;
    }
    let desk = serde_json::json!({ "name": name, "id": slug_id(name), "uid": new_tab_uid(), "folders": [] });
    if !accounts.is_empty() {
        doc["git_accounts"] = serde_json::to_value(accounts).unwrap_or_default();
    }
    doc["desks"] = serde_json::json!([desk]);
    serde_json::to_string_pretty(&doc)
        .ok()
        .is_some_and(|out| crate::crypto::write_atomic(path, &out).is_ok())
}

/// Record one of a desk's own settings back into the settings file, the same
/// read-modify-write [`save_setting`] does. `None` removes the key. Returns
/// whether it was written.
///
/// For answers a person gives while *using* a desk rather than while editing
/// its settings -- agreeing, from a tool, to what the tool does. The desk is
/// found by the id everything else calls it by
pub fn save_desk_setting(desk_id: &str, key: &str, value: Option<serde_json::Value>) -> bool {
    let path = config_file_path();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| "{}".into());
    let Ok(mut doc) = serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}'))
    else {
        crate::append_hook_log(&format!("could not record {key} for a desk: settings are not readable"));
        return false;
    };
    if !write_desk_value(&mut doc, desk_id, key, value) {
        return false;
    }
    match serde_json::to_string_pretty(&doc) {
        Ok(out) => crate::crypto::write_atomic(&path, &out).is_ok(),
        Err(_) => false,
    }
}

/// The desk entry called `desk_id` in a parsed settings file, with `key` set
/// to `value` (removed for `None`).
///
/// An entry that never had its id written is still the desk of that id -- it
/// was given one from its name when read (see [`settle_desk_ids`]), and it is
/// settled the same way here, over the same list in the same order. That id is
/// written into the entry as well, so the answer stays with this desk when
/// the name on screen changes
fn write_desk_value(
    doc: &mut serde_json::Value,
    desk_id: &str,
    key: &str,
    value: Option<serde_json::Value>,
) -> bool {
    let Some(entry) = desk_entry_mut(doc, desk_id) else {
        return false;
    };
    match value {
        Some(v) => {
            entry.insert(key.to_string(), v);
        }
        None => {
            entry.remove(key);
        }
    }
    true
}

/// The desk entry called `desk_id` in a parsed settings file, with that id
/// written into it (see [`write_desk_value`])
fn desk_entry_mut<'a>(
    doc: &'a mut serde_json::Value,
    desk_id: &str,
) -> Option<&'a mut serde_json::Map<String, serde_json::Value>> {
    let want = desk_id.trim();
    if want.is_empty() {
        return None;
    }
    // A desk or project copied by hand is told from the one it copies, as
    // reading tells it, and written down so with the change
    settle_doc_copies(doc);
    let list = doc.get_mut("desks").and_then(|d| d.as_array_mut())?;
    // By who it is, when that is what was given
    if is_tab_uid(want) {
        return list.iter_mut().find(|w| desk_is(w, want))?.as_object_mut();
    }
    let mut named: Vec<Desk> = list
        .iter()
        .map(|e| Desk {
            name: e.get("name").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
            id: e.get("id").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
            ..Default::default()
        })
        .collect();
    settle_desk_ids(&mut named);
    let at = named.iter().position(|d| d.id == want)?;
    let entry = list[at].as_object_mut()?;
    let written = entry.get("id").and_then(|v| v.as_str()).unwrap_or_default().trim().to_string();
    if written.is_empty() {
        entry.insert("id".into(), serde_json::Value::String(want.to_string()));
    }
    Some(entry)
}

pub fn config_file_path() -> std::path::PathBuf {
    let candidates = config_candidates();
    candidates
        .iter()
        .find(|p| p.exists())
        .cloned()
        .unwrap_or_else(|| candidates[0].clone())
}

/// Every MicroVM machine the settings name, and what names it: a folder on a
/// desk, or a project's own checkout.
///
/// Read from the settings as saved, since this is asked to decide whether a
/// machine may be deleted: a machine is in use while anything written down
/// points at it, whatever this run happens to have open
///
/// An error, never an empty answer, when the settings could not be read whole
/// -- the file unreadable, or a desk's own file half written by a sync: every
/// machine would read as unused, and the next press would delete one somebody
/// is working on
pub fn machines_in_use() -> Result<std::collections::BTreeMap<String, Vec<MachineUse>>, String> {
    let mut used: std::collections::BTreeMap<String, Vec<MachineUse>> = Default::default();
    let Some(cfg) = load() else { return Err(crate::i18n::t("err.machines.unreadable")) };
    let (desks, errors) = cfg.resolve_desks();
    if let Some(why) = errors.first() {
        return Err(crate::i18n::tp("err.machines.unreadable_desk", &[("why", why)]));
    }
    // A folder whose MicroVM entry is gone from the list reads as a folder
    // here, and its machine as nobody's. Its machine is still named in the
    // folder, so it is looked for there too
    let raw: serde_json::Value = config_candidates()
        .into_iter()
        .find_map(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(without_bom(&t)).ok())
        .unwrap_or_default();
    let mut named_anywhere: Vec<String> = Vec::new();
    collect_sandboxes(&raw, &mut named_anywhere);
    for d in &desks {
        for f in &d.folders {
            let Some(id) = f.host.as_ref().filter(|h| h.is_made()).and_then(|h| h.instance.clone()) else {
                continue;
            };
            let folder = f
                .name
                .clone()
                .filter(|n| !n.trim().is_empty())
                .or_else(|| f.cwd.as_ref().map(|c| c.to_string_lossy().rsplit('/').next().unwrap_or_default().to_string()))
                .unwrap_or_default();
            used.entry(id).or_default().push(MachineUse::Folder { desk: d.name.clone(), folder });
        }
        for p in &d.projects {
            for home in &p.homes {
                if let Some(id) = home.sandbox.clone() {
                    used.entry(id).or_default().push(MachineUse::Checkout { desk: d.name.clone(), project: p.name.clone() });
                }
            }
        }
    }
    for id in named_anywhere {
        used.entry(id).or_insert_with(|| vec![MachineUse::Named]);
    }
    Ok(used)
}

/// Every `"sandbox"` written anywhere in the settings file, whatever it is
/// under
fn collect_sandboxes(v: &serde_json::Value, out: &mut Vec<String>) {
    match v {
        serde_json::Value::Object(o) => {
            for (k, x) in o {
                match (k.as_str(), x.as_str()) {
                    ("sandbox", Some(id)) if !id.trim().is_empty() => out.push(id.trim().to_string()),
                    _ => collect_sandboxes(x, out),
                }
            }
        }
        serde_json::Value::Array(a) => a.iter().for_each(|x| collect_sandboxes(x, out)),
        _ => {}
    }
}

/// What a machine is to the settings (see [`machines_in_use`])
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum MachineUse {
    /// A working folder is on it
    Folder { desk: String, folder: String },
    /// A project's own checkout there, the one its worktrees are copied from
    Checkout { desk: String, project: String },
    /// Named in the settings by a folder or a project this app can no longer
    /// place (its MicroVM entry is gone from the list, say)
    Named,
}

pub fn load() -> Option<Config> {
    kept().map(|c| (*c).clone())
}

/// One thing out of the settings, without a copy of all of them.
///
/// The settings of a large desk are a big thing to copy, and much of the app
/// asks for one number or one list out of them, some of it on every frame:
/// [`load`] hands each of those a whole copy only to throw the rest away
pub fn looked<R>(take: impl FnOnce(&Config) -> R) -> Option<R> {
    kept().map(|c| take(&c))
}

/// The settings as last read, shared rather than copied
fn kept() -> Option<std::sync::Arc<Config>> {
    for path in config_candidates() {
        if let Some(c) = load_at(&path) {
            return Some(c);
        }
    }
    None
}

/// The settings in one file, read again only when the file has changed.
///
/// Asked for from all over the app -- some of it on every pass of the loop
/// that runs the tabs, to build what the window shows -- and a large desk's
/// settings are a hundred kilobytes and more to read and take apart, in a
/// folder a cloud drive may be watching. What was read is kept with the
/// file's length and the moment it was last written, and handed back while
/// both are what they were: a save, by the app or by hand, changes them
/// The longest the settings read are handed back without reading them again
const LOAD_KEPT: std::time::Duration = std::time::Duration::from_secs(5);

fn load_at(path: &std::path::Path) -> Option<std::sync::Arc<Config>> {
    type Read = (std::path::PathBuf, u64, Option<std::time::SystemTime>, std::time::Instant, std::sync::Arc<Config>);
    static LAST: std::sync::Mutex<Option<Read>> = std::sync::Mutex::new(None);
    let meta = std::fs::metadata(path).ok()?;
    let (len, written) = (meta.len(), meta.modified().ok());
    if written.is_some()
        && let Some((p, l, w, at, c)) = LAST.lock().unwrap_or_else(|e| e.into_inner()).as_ref()
        && (p.as_path(), *l, *w) == (path, len, written)
        // And never for long: a disk that keeps times only to the second or
        // two can be written twice at the same length within one of them
        && at.elapsed() < LOAD_KEPT
    {
        return Some(std::sync::Arc::clone(c));
    }
    let text = std::fs::read_to_string(path).ok()?;
    let c = serde_json::from_str::<Config>(without_bom(&text)).ok().filter(|c| !c.folders.is_empty() || !c.desks.is_empty())?;
    let c = std::sync::Arc::new(c);
    // Kept only when what was read is what the length and time were taken of:
    // a file written between the two is read again next time
    if text.len() as u64 == len {
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((path.to_path_buf(), len, written, std::time::Instant::now(), std::sync::Arc::clone(&c)));
    }
    Some(c)
}

#[cfg(test)]
mod load_tests {
    /// The settings read again are the ones last read while the file has not
    /// changed, and what was written since as soon as it has
    #[test]
    fn the_settings_are_read_again_only_when_the_file_changed() {
        let path = std::env::temp_dir().join(format!("sk-load-{}.json", std::process::id()));
        let write = |name: &str| std::fs::write(&path, format!(r#"{{"desks":[{{"name":"{name}","folders":[]}}]}}"#)).unwrap();
        let name = || super::load_at(&path).map(|c| c.desks[0].name.clone());
        write("First");
        assert_eq!(name().as_deref(), Some("First"));
        assert_eq!(name().as_deref(), Some("First"), "read the same while it stands");
        // Longer, so it is a change even where the disk keeps the time coarsely
        write("Second one");
        assert_eq!(name().as_deref(), Some("Second one"), "a change was not read");
        std::fs::write(&path, "not settings").unwrap();
        assert_eq!(name(), None, "what is not settings is no settings");
        let _ = std::fs::remove_file(&path);
    }
}

#[cfg(test)]
mod marked_tab_tests {
    /// A tab the app put on the desk for a while comes out by its mark,
    /// wherever it was written, and nothing else does
    #[test]
    fn a_marked_tab_comes_out_and_nothing_else_does() {
        let path = std::env::temp_dir().join(format!("sk-marked-{}.json", std::process::id()));
        let doc = serde_json::json!({"desks": [{"name": "A", "folders": [
            {"cwd": "/w", "tabs": [
                {"name": "codex", "command": "codex"},
                {"name": "codex sign-in", "command": "env codex login", "sign_in_for": "3"},
                {"name": "other sign-in", "command": "env x", "sign_in_for": "4", "children": []},
            ]},
            {"cwd": "/v", "tabs": [{"name": "kept", "command": "sh", "children": [{"name": "child", "sign_in_for": "3"}]}]},
        ]}]});
        std::fs::write(&path, doc.to_string()).unwrap();
        assert_eq!(super::drop_marked_tabs_at(&path, "sign_in_for", Some("3"), None).unwrap(), 2);
        let left = std::fs::read_to_string(&path).unwrap();
        assert!(left.contains("\"codex\"") && left.contains("other sign-in") && left.contains("\"kept\""));
        assert!(!left.contains("\"child\"") && !left.contains("codex sign-in"));
        assert_eq!(super::drop_marked_tabs_at(&path, "sign_in_for", None, None).unwrap(), 1, "every one left at a start");
        assert_eq!(super::drop_marked_tabs_at(&path, "sign_in_for", None, None).unwrap(), 0);
        // One of an earlier step, in the folder of this one, goes with it
        let doc = serde_json::json!({"desks": [{"name": "A", "folders": [
            {"cwd": "/w", "host": "vm", "tabs": [{"name": "codex sign-in", "sign_in_for": "1"}, {"name": "codex"}]},
            {"cwd": "/w", "host": "other", "tabs": [{"name": "codex sign-in", "sign_in_for": "1"}]},
        ]}]});
        std::fs::write(&path, doc.to_string()).unwrap();
        assert_eq!(super::drop_marked_tabs_at(&path, "sign_in_for", Some("7"), Some(("/w", "vm"))).unwrap(), 1, "only the folder named");
        let _ = std::fs::remove_file(&path);
        assert_eq!(super::drop_marked_tabs_at(&path, "sign_in_for", None, None).unwrap(), 0, "no settings, nothing to do");

        // A mark taken off, and the tabs that had it left where they are
        std::fs::write(
            &path,
            r#"{"desks": [{"name": "d", "tabs": [
                {"name": "receipt", "command": "browser https://shop.example/receipt", "window_of": "A1"},
                {"name": "kept", "command": "sh", "children": [{"name": "child", "window_of": "B2"}]}
            ]}]}"#,
        )
        .unwrap();
        assert_eq!(super::strip_marks_at(&path, "window_of").unwrap(), 2);
        let after = std::fs::read_to_string(&path).unwrap();
        assert!(!after.contains("window_of") && after.contains("receipt") && after.contains("child"), "{after}");
        assert_eq!(super::strip_marks_at(&path, "window_of").unwrap(), 0);
    }
}

#[cfg(test)]
mod left_behind_tests {
    use super::{LEFT_UNUSED, tidy_data_folder};
    use std::time::{Duration, SystemTime};

    fn names(dir: &std::path::Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    fn data_folder(tag: &str) -> std::path::PathBuf {
        let data = std::env::temp_dir().join(tag).join("data");
        let _ = std::fs::remove_dir_all(&data);
        for d in ["source/.git", "webview2/EBWebView", "update/prev", "backup", "bin"] {
            std::fs::create_dir_all(data.join(d)).unwrap();
        }
        for f in ["conversations.db", "clients.json", "version", "running.lock", "api-1.sock"] {
            std::fs::write(data.join(f), "x").unwrap();
        }
        data
    }

    #[test]
    fn the_data_folder_left_behind_goes_once_nothing_writes_there_for_months() {
        let data = data_folder("left-data");
        let now = SystemTime::now();
        assert_eq!(tidy_data_folder(&data, &[], now), 0, "taken away while a copy may still write there");
        let later = now + LEFT_UNUSED + Duration::from_secs(60);
        assert_eq!(tidy_data_folder(&data, &[], later), 4);
        assert_eq!(names(&data), ["api-1.sock", "backup", "bin", "running.lock", "update", "version"], "what stays with the program went, or state stayed");
    }

    #[test]
    fn a_browser_kept_with_the_program_stays() {
        let data = data_folder("left-data-portable");
        let later = SystemTime::now() + LEFT_UNUSED + Duration::from_secs(60);
        assert_eq!(tidy_data_folder(&data, &[data.join("webview2")], later), 3);
        assert!(data.join("webview2").is_dir(), "the browser the settings keep here went");
    }

    #[test]
    fn a_browser_folder_named_inside_or_around_the_data_folder_stays() {
        let data = data_folder("left-data-named");
        let later = SystemTime::now() + LEFT_UNUSED + Duration::from_secs(60);
        // Named straight at a folder inside: what holds it stays, the rest goes
        std::fs::create_dir_all(data.join("source").join("mine")).unwrap();
        assert_eq!(tidy_data_folder(&data, &[data.join("source").join("mine")], later), 3);
        assert!(data.join("source").join("mine").is_dir());
        // Named at the data folder itself: nothing in it goes
        let again = data_folder("left-data-named-whole");
        assert_eq!(tidy_data_folder(&again, &[again.clone()], later), 0);
    }

    #[test]
    fn one_thing_written_lately_keeps_all_of_it() {
        let data = data_folder("left-data-written");
        let later = SystemTime::now() + LEFT_UNUSED + Duration::from_secs(60);
        std::fs::File::options().write(true).open(data.join("clients.json")).unwrap().set_modified(later).unwrap();
        assert_eq!(tidy_data_folder(&data, &[], later), 0);
        assert!(data.join("conversations.db").exists());
    }
}

#[cfg(test)]
mod pair_desks_tests {
    use super::{Desk, derived_desk_uid, pair_desks};

    /// A desk as settings with no uid written are read: who it is worked out
    /// from its id
    fn desk(id: &str, name: &str) -> Desk {
        Desk { id: id.into(), name: name.into(), uid: derived_desk_uid(id), ..Default::default() }
    }

    fn written(uid: &str, id: &str, name: &str) -> Desk {
        Desk { uid: uid.into(), ..desk(id, name) }
    }

    /// A desk is found again by who it is: a desk given another's old id, or
    /// its old name, is not handed that desk's running tabs
    #[test]
    fn a_desk_is_found_again_by_who_it_is() {
        let (a, b) = ("11111111-1111-4111-8111-111111111111", "22222222-2222-4222-8222-222222222222");
        let before = [written(a, "work", "Work")];
        // Its id and name changed, and a new desk given both
        let after = [written(b, "work", "Work"), written(a, "office", "Office")];
        assert_eq!(pair_desks(&before, &after), vec![Some(1)], "a desk given another's old id took its tabs");
        // Deleted, and a new desk given its id and name
        let after = [written(b, "work", "Work")];
        assert_eq!(pair_desks(&before, &after), vec![None]);
        // Its uid written as the settings are saved: the same desk
        let before = [desk("work", "Work")];
        let after = [written(&derived_desk_uid("work"), "work", "Work")];
        assert_eq!(pair_desks(&before, &after), vec![Some(0)]);
        // A desk with a uid of its own is never found by name
        let before = [written(a, "work", "Work")];
        let after = [desk("work-2", "Work")];
        assert_eq!(pair_desks(&before, &after), vec![None]);
    }

    /// Settings with no uid written: a desk is found again by its id, not by
    /// what it is called
    #[test]
    fn a_desk_is_found_again_by_its_id() {
        let before = [desk("default", "DEFAULT"), desk("space", "ワークスペース")];
        // Renamed, and the other one deleted
        let after = [desk("default", "ワイアード＆エコ")];
        assert_eq!(pair_desks(&before, &after), vec![Some(0), None], "a renamed desk is taken for a deleted one");

        // Moved in the list
        let after = [desk("space", "ワークスペース"), desk("default", "DEFAULT")];
        assert_eq!(pair_desks(&before, &after), vec![Some(1), Some(0)]);

        // A new desk given a deleted desk's name is a new desk
        let after = [desk("default", "DEFAULT"), desk("space-2", "ワークスペース")];
        assert_eq!(pair_desks(&before, &after), vec![Some(0), Some(1)], "an id changed by hand still finds it by name");
        let before = [desk("default", "DEFAULT"), desk("space", "ワークスペース"), desk("new", "新規")];
        let after = [desk("default", "DEFAULT"), desk("new", "ワークスペース")];
        assert_eq!(
            pair_desks(&before, &after),
            vec![Some(0), None, Some(1)],
            "a desk that took a deleted one's name was handed that desk's tabs"
        );
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn project_edits_preserve_unknown_fields_and_refuse_broken_files() {
        let dir = crate::test_temp("project-edit-contract");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let original = "\u{feff}{\"future\":42,\"desks\":[{\"id\":\"work\",\"name\":\"Work\",\"projects\":[{\"name\":\"App\",\"future\":{\"keep\":true}}]}]}";
        std::fs::write(&path, original).unwrap();
        super::with_project(&path, "work", "App", None, |p| {
            p.insert("archived".into(), serde_json::json!(true));
            Ok(())
        }).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&saved).unwrap();
        assert_eq!(doc["future"], 42);
        assert_eq!(doc["desks"][0]["projects"][0]["future"]["keep"], true);
        assert_eq!(doc["desks"][0]["projects"][0]["archived"], true);
        // Removing a project that has gone away must not recreate it or write.
        super::with_project(&path, "work", "gone", None, |_| panic!("missing project edited")).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), saved);
        // A failed mutation never writes a partial change either.
        assert!(super::with_project(&path, "work", "App", None, |p| {
            p.clear(); anyhow::bail!("refused")
        }).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), saved);
        std::fs::write(&path, "{unfinished").unwrap();
        assert!(super::with_project(&path, "work", "App", None, |_| Ok(())).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{unfinished");
    }

    /// A line limit written too large to hold, or below nothing, is read as
    /// the nearest one there is -- and the rest of the settings with it
    #[test]
    fn a_line_limit_out_of_range_does_not_take_the_settings_down() {
        let read = |n: &str| {
            serde_json::from_str::<super::Config>(&format!(r#"{{"confer": {{"line_max": {n}}}}}"#))
                .map(|c| c.confer.line_max)
                .map_err(|e| e.to_string())
        };
        assert_eq!(read("4294967296"), Ok(u32::MAX));
        assert_eq!(read("-5"), Ok(0));
        assert_eq!(read("80"), Ok(80));
        assert!(read("\"long\"").is_err(), "a word is not a count");
        let none = serde_json::from_str::<super::Config>("{}").unwrap();
        assert_eq!((none.confer.open, none.confer.line_max), (true, 80));
    }

    /// What the column remembers goes into the page as it is, so only the
    /// three kinds and names shaped like a panel's are let through
    #[test]
    fn the_columns_memory_reaches_the_page_only_as_names() {
        let kept: std::collections::BTreeMap<String, String> = [
            ("ai", "convo"),
            ("term", "git"),
            ("browser", "</script><script>x"),
            ("elsewhere", "files"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        assert_eq!(super::side_panels_of(Some(&kept)), r#"{"ai":"convo","term":"git"}"#);
        assert_eq!(super::side_panels_of(None), "{}");
        assert!(super::side_panel_name_ok("console"));
        assert!(!super::side_panel_name_ok("Console"));
        assert!(!super::side_panel_name_ok(""));
    }

    #[test]
    fn backspace_leads_the_key_row_whatever_order_was_written() {
        let keys = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(super::cast_keys_default()[0], "backspace");
        assert_eq!(super::backspace_first(keys(&["esc", "Backspace", "enter"])), keys(&["backspace", "esc", "enter"]));
        // A row written without it gets it all the same: the phone has no other
        assert_eq!(super::backspace_first(keys(&["esc", "enter"])), keys(&["backspace", "esc", "enter"]));
    }


    #[test]
    fn token_names_can_change_without_changing_credentials_or_project_choices() {
        let mut spec = super::GitAccountSpec {
            name: "git-stable-key".into(), label: Some("VM token 日本語".into()),
            login: Some("octocat".into()), ..Default::default()
        };
        let look = |key: &str| (key == "git/git-stable-key").then(|| "saved-token".to_string());
        for label in ["VM token 日本語", "Renamed token"] {
            spec.label = Some(label.into());
            let chosen = super::GitUse::Account { spec: spec.clone() };
            assert_eq!(chosen.written(), "git-stable-key");
            assert_eq!(spec.token(&look).as_deref(), Some("saved-token"));
            assert_eq!(chosen.to_git(true, &look).unwrap().account.as_deref(), Some(label));
            assert!(chosen.who().contains(label));
            assert!(spec.no_token_said().contains(label));
            assert!(!spec.no_token_said().contains("git-stable-key"));
        }
        spec.label = Some("  ".into());
        assert_eq!(spec.shown(), "git-stable-key");
    }

    fn accounts_desk() -> super::Desk {
        let spec = |name: &str, host: Option<&str>, owners: &[&str]| super::GitAccountSpec {
            name: name.into(),
            host: host.map(str::to_string),
            owners: owners.iter().map(|o| o.to_string()).collect(),
            ..Default::default()
        };
        super::Desk {
            id: "work".into(),
            git_accounts: vec![
                spec("home", None, &["me"]),
                spec("lab", Some("gitlab.example.com"), &["acme"]),
                spec("company", None, &["Acme"]),
                spec("key", None, &[]),
            ],
            ..Default::default()
        }
    }

    /// A choice is read as written, and nothing is chosen for anybody: no
    /// choice is "nobody chose", not the first account and not this PC's git
    #[test]
    fn a_git_choice_is_looked_up_and_never_made_up() {
        use super::GitUse;
        let mut desk = accounts_desk();
        desk.git_accounts[3].method = Some("ssh".into());
        desk.git_accounts[3].key = Some("Z:/no/such/key".into());
        assert_eq!(desk.git_use(None), GitUse::Unset);
        assert_eq!(desk.git_use(Some("  ")), GitUse::Unset);
        assert_eq!(desk.git_use(Some(super::THIS_PC)), GitUse::Pc(None));
        // One of the PC's GitHub accounts by name, written back the same way
        let as_one = desk.git_use(Some("@pc:octo-cat"));
        assert_eq!(as_one, GitUse::Pc(Some("octo-cat".into())));
        assert_eq!(as_one.written(), "@pc:octo-cat");
        // One of GitHub CLI's accounts by host and login, written back the same way
        let by_gh = desk.git_use(Some("@gh:github.com/octo-cat"));
        assert_eq!(by_gh, GitUse::Gh { host: "github.com".into(), login: "octo-cat".into() });
        assert_eq!(by_gh.written(), "@gh:github.com/octo-cat");
        assert_eq!(by_gh.pr_account().as_deref(), Some("@gh:github.com/octo-cat"));
        assert_eq!(super::gh_choice("@gh:octo-cat"), None);
        assert_eq!(super::gh_choice("@gh:a b/c"), None);
        // Not a user name GitHub could have: not a choice of the PC's git at all
        assert_eq!(super::pc_choice("@pc:"), None);
        assert_eq!(super::pc_choice("@pc:a b"), None);
        assert_eq!(super::pc_choice("@pcx"), None);
        assert_eq!(desk.git_use(Some("gone")), GitUse::Missing("gone".into()));
        let home = desk.git_use(Some("home"));
        assert!(matches!(&home, GitUse::Account { spec } if spec.name == "home"));

        let nothing = |_: &str| None;
        // Nothing chosen: a server is reached the way git on this PC already
        // signs in, and a commit is handed no credential at all
        assert!(matches!(GitUse::Unset.to_git(true, &nothing).map(|a| a.auth), Ok(crate::git::Auth::Own)));
        assert!(matches!(GitUse::Unset.to_git(false, &nothing).map(|a| a.auth), Ok(crate::git::Auth::Sealed)));
        // A name that has gone is refused either way: its commits were meant
        // to carry that account's name
        assert!(GitUse::Missing("gone".into()).to_git(false, &nothing).is_err());
        // An account with no token stored cannot sign in, and says which
        let err = home.to_git(true, &nothing).err().unwrap_or_default();
        assert!(err.contains("home"), "{err}");
        // With one, the token goes to its own server only
        let stored = |k: &str| (k == "git/home").then(|| " tok ".to_string());
        match home.to_git(true, &stored).map(|a| a.auth) {
            Ok(crate::git::Auth::Token { host, login, token }) => {
                assert_eq!((host.as_str(), login.as_str(), token.as_str()), ("github.com", "x-access-token", "tok"));
            }
            _ => panic!("a token account did not sign in with its token"),
        }
        // A key file that is not there is said before git is started
        assert!(desk.git_use(Some("key")).to_git(true, &nothing).is_err());
        // The PC's own git is a choice like any other, and asks nothing of the store
        assert!(matches!(GitUse::Pc(None).to_git(true, &nothing).map(|a| a.auth), Ok(crate::git::Auth::Own)));
        match as_one.to_git(true, &nothing).map(|a| a.auth) {
            Ok(crate::git::Auth::PcAs { host, login }) => assert_eq!((host.as_str(), login.as_str()), ("github.com", "octo-cat")),
            _ => panic!("the PC's git was not told which account to sign in as"),
        }

        // Pull request numbers are read as the same account, on GitHub only
        assert_eq!(GitUse::Pc(None).pr_account().as_deref(), Some(super::THIS_PC));
        assert_eq!(as_one.pr_account().as_deref(), Some("@pc:octo-cat"));
        assert_eq!(home.pr_account().as_deref(), Some("home"));
        assert_eq!(desk.git_use(Some("lab")).pr_account(), None);
        // ...and nothing chosen reads them as this PC's git, the same as it signs in
        assert_eq!(GitUse::Unset.pr_account().as_deref(), Some(super::THIS_PC));
    }

    /// The accounts that say they are for a repository's owner are offered
    /// first -- in any case of the owner's name -- then that server's, then
    /// the rest, each group as written
    #[test]
    fn accounts_meant_for_the_owner_come_first() {
        let desk = accounts_desk();
        let order = |host, owner| {
            super::git_accounts_for(&desk.git_accounts, host, owner)
                .into_iter()
                .map(|(a, fits)| format!("{}{}", a.name, if fits { "*" } else { "" }))
                .collect::<Vec<_>>()
        };
        assert_eq!(order(Some("github.com"), Some("acme")), ["company*", "home", "key", "lab"]);
        assert_eq!(order(Some("github.com"), Some("me")), ["home*", "company", "key", "lab"]);
        // An account of another server is not for this repository whatever
        // owners it names
        assert_eq!(order(None, None), ["home", "lab", "company", "key"]);
    }

    /// Choosing by line in the worktree dialog writes the project's own rules:
    /// a line with none gets one, a line with one is changed in place, and a
    /// line's replacements stay while it is still copied with them
    #[test]
    fn a_choice_by_line_becomes_the_projects_rule() {
        let here = std::env::current_dir().unwrap();
        let Some(main) = crate::repo::main_checkout(&here) else { return }; // built outside a checkout
        let at = main.display().to_string().replace('\\', "/");
        let mut doc = serde_json::json!({
            "desks": [{"name": "Work", "id": "work",
                "folders": [{"cwd": here.display().to_string(), "tabs": []}],
                "projects": [{"name": "app", "at": at, "bring": [
                    {"pattern": ".env", "how": "replace", "replace": [{"find": "a", "with": "b"}]},
                    {"pattern": "cache/", "source": "web/.gitignore", "how": "link"}
                ]}]}]
        });
        let work = serde_json::from_value::<super::Config>(doc.clone()).unwrap().resolve_desks().0.remove(0);
        let choice = |source: &str, pattern: &str, how: &str| super::BringChoice {
            source: source.into(),
            pattern: pattern.into(),
            how: how.into(),
        };
        assert!(super::write_bring_choices(&mut doc, &work, &here, &[
            choice(".gitignore", "tmp/", "skip"),
            choice("web/.gitignore", "cache/", "skip"),
            choice(".gitignore", ".env", "replace"),
            choice(".gitignore", "junk", "nonsense"),
        ], &[]));
        let rules = doc["desks"][0]["projects"][0]["bring"].as_array().unwrap().clone();
        assert_eq!(rules.len(), 3, "{rules:?}");
        assert_eq!(rules[0]["replace"][0]["find"], "a", "the replacements of a line still copied with them went");
        assert_eq!(rules[1]["how"], "skip", "the line of another ignore file was not changed in place");
        assert_eq!(rules[2], serde_json::json!({"pattern": "tmp/", "how": "skip"}), "a new line is not written as the settings write one");

        // Copied plainly from now on: its replacements are not kept for nothing
        let work = serde_json::from_value::<super::Config>(doc.clone()).unwrap().resolve_desks().0.remove(0);
        assert!(super::write_bring_choices(&mut doc, &work, &here, &[choice(".gitignore", ".env", "copy")], &[]));
        assert!(doc["desks"][0]["projects"][0]["bring"][0].get("replace").is_none());

        // What the project now says is what the next worktree is offered
        let work = serde_json::from_value::<super::Config>(doc.clone()).unwrap().resolve_desks().0.remove(0);
        let rules = &work.project_of(&here).expect("the folder lost its project").bring;
        assert!(rules.iter().any(|r| r.is_for(".gitignore", "tmp/") && r.how == "skip"));
        assert!(rules.iter().any(|r| r.is_for("web/.gitignore", "cache/") && r.how == "skip"));

        // A place inside: written after the lines, changed in place, taken away
        let place = |path: &str, how: &str| super::BringPlace { path: path.into(), how: how.into() };
        let bring = |doc: &serde_json::Value| doc["desks"][0]["projects"][0]["bring"].as_array().unwrap().clone();
        let lines_before = bring(&doc).len();
        assert!(super::write_bring_choices(&mut doc, &work, &here, &[], &[place(".claude/worktrees/", "skip")]));
        assert_eq!(bring(&doc).last().unwrap(), &serde_json::json!({"path": ".claude/worktrees/", "how": "skip"}));
        assert!(super::write_bring_choices(&mut doc, &work, &here, &[], &[place(" .claude/worktrees/ ", "link")]));
        assert_eq!(bring(&doc).len(), lines_before + 1, "a place written again was written twice");
        assert_eq!(bring(&doc).last().unwrap()["how"], "link");
        let work = serde_json::from_value::<super::Config>(doc.clone()).unwrap().resolve_desks().0.remove(0);
        let kept = &work.project_of(&here).expect("the folder lost its project").bring;
        assert!(kept.iter().any(|r| r.path.as_deref() == Some(".claude/worktrees/") && r.how == "link"));
        assert!(super::write_bring_choices(&mut doc, &work, &here, &[], &[place(".claude/worktrees/", "")]));
        assert_eq!(bring(&doc).len(), lines_before, "an empty how did not take the place's rule away");
    }

    /// A choice made at the git column lands on the git tab it was made on, or
    /// on the project of the folder it was made beside -- and nowhere else
    #[test]
    fn a_git_choice_is_written_where_it_belongs() {
        let here = std::env::current_dir().unwrap();
        let mut doc = serde_json::json!({
            "desks": [
                {"name": "Other", "id": "other", "folders": [{"cwd": "C:/elsewhere", "tabs": [{"name": "Git", "command": "git"}]}]},
                {"name": "Work", "id": "work", "folders": [
                    {"cwd": "C:/elsewhere", "tabs": [
                        {"name": "Git", "command": "git"},
                        {"name": "Second", "id": "g2", "command": "git"}
                    ]}
                ]}
            ]
        });
        let desks = |doc: &serde_json::Value| {
            serde_json::from_value::<super::Config>(doc.clone()).unwrap().resolve_desks().0
        };
        let work = desks(&doc).into_iter().find(|d| d.id == "work").unwrap();
        assert!(super::write_git_choice(&mut doc, &work, super::GitChoiceAt::Tab("Git"), "home"));
        assert_eq!(doc["desks"][1]["folders"][0]["tabs"][0]["git_account"], "home");
        assert!(doc["desks"][0]["folders"][0]["tabs"][0].get("git_account").is_none(), "it reached another desk");
        assert!(super::write_git_choice(&mut doc, &work, super::GitChoiceAt::Tab("g2"), "@pc"));
        assert_eq!(doc["desks"][1]["folders"][0]["tabs"][1]["git_account"], "@pc");
        assert!(super::write_git_choice(&mut doc, &work, super::GitChoiceAt::Tab("Git"), ""));
        assert!(doc["desks"][1]["folders"][0]["tabs"][0].get("git_account").is_none(), "clearing left a key behind");
        assert!(!super::write_git_choice(&mut doc, &work, super::GitChoiceAt::Tab("nobody"), "home"));

        // Beside a folder: its repository has no project yet, so one is made
        // for it, pointed at its own checkout
        let Some(main) = crate::repo::main_checkout(&here) else { return }; // built outside a checkout
        assert!(super::write_git_choice(&mut doc, &work, super::GitChoiceAt::Folder(&here), "home"));
        let made = doc["desks"][1]["projects"][0].clone();
        assert_eq!(made["git_account"], "home");
        assert_eq!(made["at"], main.display().to_string().replace('\\', "/"));
        // ...and from then on the choice is that project's, changed in place
        let work = desks(&doc).into_iter().find(|d| d.id == "work").unwrap();
        assert_eq!(work.git_use_of_folder(&here).1.as_deref(), made["name"].as_str());
        assert!(super::write_git_choice(&mut doc, &work, super::GitChoiceAt::Folder(&here), "@pc"));
        assert_eq!(doc["desks"][1]["projects"].as_array().unwrap().len(), 1, "a second project was made");
        assert_eq!(doc["desks"][1]["projects"][0]["git_account"], "@pc");
    }

    /// A git account's token belongs to the account, and is left over when
    /// the account is gone
    #[test]
    fn a_git_token_without_its_account_is_left_over() {
        let cfg: super::Config = serde_json::from_value(serde_json::json!({
            "git_accounts": [{"name": "home"}],
            "desks": [{"name": "Work", "id": "work"}]
        }))
        .unwrap();
        let keys = ["git/home".to_string(), "git/gone".to_string(), "git/work/home".to_string()];
        assert_eq!(super::orphan_secrets(&cfg, &keys), ["git/gone".to_string(), "git/work/home".to_string()]);
    }

    /// An answer given from a tool lands on the desk it was given for, found
    /// by its id -- including a desk whose id was never written and comes from
    /// its name -- and nowhere else
    #[test]
    fn a_desk_answer_lands_on_that_desk() {
        let mut doc = serde_json::json!({
            "language": "ja",
            "desks": [
                {"name": "Work", "id": "work"},
                {"name": "Home Stuff"},
            ]
        });
        assert!(super::write_desk_value(&mut doc, "work", "summary_ai", Some("claude".into())));
        assert_eq!(doc["desks"][0]["summary_ai"], "claude");
        assert!(doc["desks"][1].get("summary_ai").is_none(), "it was written to the next desk");

        let settled = super::slug_id("Home Stuff");
        assert!(super::write_desk_value(&mut doc, &settled, "summary_ai", Some("codex".into())));
        assert_eq!(doc["desks"][1]["summary_ai"], "codex");
        assert_eq!(doc["desks"][1]["id"], settled.as_str(), "the call-name settled from the name was not written down");

        assert!(super::write_desk_value(&mut doc, "work", "summary_ai", None));
        assert!(doc["desks"][0].get("summary_ai").is_none(), "the removal did not go away");
        assert!(!super::write_desk_value(&mut doc, "nobody", "summary_ai", Some("x".into())));
        assert!(!super::write_desk_value(&mut doc, "", "summary_ai", Some("x".into())));
        assert_eq!(doc["language"], "ja", "other settings changed");
    }

    /// The screen offers an automation name while you type; the app settles on
    /// one when it reads a file nobody typed into. They have to be the same
    /// name, or a desk would arrive under one spelling and be filed under
    /// another. These are the settings screen's own answers (`slugId` in
    /// webui.rs, run in node), so a change on either side breaks this test.
    #[test]
    fn an_inferred_name_matches_the_one_the_settings_screen_offers() {
        use super::slug_id;
        for (name, want) in [
            ("My Tab", "my-tab"),
            ("claude", "claude"),
            ("a", "a"),
            // Nothing latin to make a slug from: a short hash stands in
            ("実装", "orgq9"),
            ("検査", "z3cio"),
            ("本番サーバー", "0iwye"),
            ("レビュー担当", "bqqvx"),
            ("日本語テスト", "83iht"),
            // One latin letter is still a slug, hash or no hash
            ("デスクA", "a"),
            ("", ""),
        ] {
            assert_eq!(slug_id(name), want, "the automation name for {name}");
        }
    }

    /// A tab named nothing is called what its command makes it, however the
    /// nothing was written: a blank name read as a name gave the tab one
    /// title on launch and another when the settings were read again, and
    /// every save started it anew (2026-10-20)
    #[test]
    fn a_blank_tab_name_is_no_name() {
        let cfg: super::Config = serde_json::from_str(
            r#"{"desks":[{"name":"d","folders":[{"tabs":[{"name":"","command":"claude"},{"name":"  ","command":"codex"},{"command":"bash"}]}]}]}"#,
        )
        .unwrap();
        let (desk, _) = cfg.resolve_desks();
        assert!(desk[0].tabs.iter().all(|t| t.cfg.name.is_none()));
        assert_eq!(super::one_tab("", "claude").get("name"), None);
        // ...and a line written with a blank name is still found as that tab
        let mark = super::TabMark { id: None, uid: None, name: None, argv: vec!["claude".into()], folder: None };
        assert!(mark.fits(&serde_json::json!({"name": " ", "command": "claude"})));
        assert_eq!(super::one_tab(" Git Bash ", "bash")["name"], "Git Bash");
    }

    /// Automation reaches a tab by its id and by nothing else, so every tab
    /// needs one and no two may share one -- including tabs in different
    /// working folders, which automation does not distinguish
    #[test]
    fn every_tab_ends_up_with_a_name_automation_can_say() {
        let cfg: super::Config = serde_json::from_str(
            r#"{"desks":[{"name":"project","folders":[
                 {"tabs":[{"name":"実装","command":"claude"},
                          {"name":"My Tab","command":"codex"},
                          {"command":"bash"}]},
                 {"tabs":[{"name":"実装","command":"claude"},
                          {"id":"rev","name":"検査","command":"codex"},
                          {"id":"rev","name":"検査2","command":"codex"}]}]}]}"#,
        )
        .unwrap();
        let (desk, errs) = cfg.resolve_desks();
        let ids: Vec<String> = desk[0].tabs.iter().map(|t| t.cfg.id.clone().unwrap()).collect();
        assert_eq!(
            ids,
            [
                "orgq9",   // a name in Japanese, with no ASCII to make an id from
                "my-tab",  // My Tab
                "bash",    // with no name, from the command
                "orgq9-2", // the same Japanese name again. A different folder does not make it reusable
                "rev",
                "rev-2", // a duplicate written by hand is shifted
            ]
        );
        assert!(
            errs.iter().any(|e| e.contains("rev")),
            "it does not keep quiet about shifting it: {errs:?}"
        );
    }

    /// The name on screen is a label -- two desks may be called the same
    /// thing -- so what secrets and automation are filed under is settled apart
    /// from it, once, and left alone afterwards
    #[test]
    fn every_desk_ends_up_with_a_name_of_its_own() {
        let cfg: super::Config = serde_json::from_str(
            r#"{"desks":[{"name":"本番"},
                              {"name":"本番"},
                              {"name":"Blog","id":"written"},
                              {"name":"Other","id":"written"}]}"#,
        )
        .unwrap();
        let (desk, errs) = cfg.resolve_desks();
        let ids: Vec<&str> = desk.iter().map(|w| w.id.as_str()).collect();
        assert_eq!(ids, ["fazcj", "fazcj-2", "written", "written-2"]);
        // The display names are left exactly as the person wrote them
        assert_eq!(desk[0].name, "本番");
        assert_eq!(desk[1].name, "本番");
        assert!(
            errs.iter().any(|e| e.contains("written")),
            "it does not keep quiet about shifting it: {errs:?}"
        );
    }

    /// What is written back onto a tab (how its split row is divided) has to
    /// reach the tab wherever that tab is written: a working folder inside a
    /// desk is where every tab a person makes today lives, and a walk that
    /// only knew the flat list and a desk's own dropped it on the floor
    #[test]
    fn a_key_reaches_a_tab_wherever_it_is_written() {
        use serde_json::json;
        let mut doc = json!({
            "tabs": [{"id": "flat", "command": "sh"}],
            "desks": [{
                "name": "project",
                "tabs": [{"id": "old", "command": "sh"}],
                "folders": [{"tabs": [
                    {"id": "coder", "name": "実装", "command": "claude", "children": [
                        {"id": "deep", "command": "codex"}
                    ]}
                ]}]
            }]
        });
        let aim = |doc: &mut serde_json::Value, who: &str, at: Option<&str>| {
            let mut hit = false;
            let value = at.map(|a| json!(a));
            super::write_on_tab(doc, who, "note", value.as_ref(), &mut hit);
            hit
        };
        for who in ["flat", "old", "coder", "deep"] {
            assert!(aim(&mut doc, who, Some("page")), "it does not reach {who}");
        }
        assert_eq!(doc["desks"][0]["folders"][0]["tabs"][0]["note"], "page");
        assert_eq!(
            doc["desks"][0]["folders"][0]["tabs"][0]["children"][0]["note"],
            "page"
        );
        // Clearing takes the key away rather than leaving an empty one behind
        assert!(aim(&mut doc, "coder", None));
        assert!(doc["desks"][0]["folders"][0]["tabs"][0].get("note").is_none());
        // The name on screen is not an address, here either: aiming at the tab's display name
        // must not land on the tab that merely displays that name
        assert!(!aim(&mut doc, "実装", Some("page")), "it was written using the name on screen");
    }

    /// A settings file outlives the version that wrote it.
    ///
    /// Tabs used to be written beside the folders rather than inside one. When
    /// that stopped being read, every tab in an older file stopped existing --
    /// no error, no warning, a desk that opened empty and a person with
    /// no way to tell why. They are read again, into the folder they would
    /// have been put in.
    #[test]
    fn tabs_written_the_old_way_are_still_someones_tabs() {
        let old: Config = serde_json::from_str(
            r#"{"desks":[{"name":"project","tabs":[
                 {"name":"coder","command":"claude"},
                 {"name":"reviewer","command":"codex"}]}]}"#,
        )
        .unwrap();
        let (desk, errs) = old.resolve_desks();
        assert!(errs.is_empty(), "{errs:?}");
        assert_eq!(desk.len(), 1);
        let names: Vec<&str> = desk[0].tabs.iter().map(|t| t.cfg.name.as_deref().unwrap_or("")).collect();
        assert_eq!(names, vec!["coder", "reviewer"], "the old-style tabs are not gone");
        assert_eq!(desk[0].folders.len(), 1, "only one container folder is made");

        // Written both ways, the ones inside a folder come first and the older
        // ones follow: the file says where they sit, and the migration adds
        let both: Config = serde_json::from_str(
            r#"{"desks":[{"name":"p",
                 "folders":[{"cwd":"D:/a","tabs":[{"name":"inside","command":"cmd"}]}],
                 "tabs":[{"name":"outside","command":"cmd"}]}]}"#,
        )
        .unwrap();
        let (desk, _) = both.resolve_desks();
        let names: Vec<&str> = desk[0].tabs.iter().map(|t| t.cfg.name.as_deref().unwrap_or("")).collect();
        assert_eq!(names, vec!["inside", "outside"]);

        // The same shape without desks at all
        let flat: Config = serde_json::from_str(
            r#"{"tabs":[{"name":"only","command":"cmd"}]}"#,
        )
        .unwrap();
        let (desk, _) = flat.resolve_desks();
        assert_eq!(desk.len(), 1, "a settings file with only tabs still makes one screen");
        assert_eq!(desk[0].tabs.len(), 1);

        // And the current shape is untouched by any of this
        let now: Config = serde_json::from_str(
            r#"{"desks":[{"name":"p","folders":[{"cwd":"D:/a",
                 "tabs":[{"name":"one","command":"cmd"}]}]}]}"#,
        )
        .unwrap();
        let (desk, _) = now.resolve_desks();
        assert_eq!(desk[0].tabs.len(), 1);
        assert_eq!(desk[0].folders.len(), 1);
    }
    use super::*;

    /// Which branches refuse a direct commit is the project's answer, and a
    /// project that has not given one gets the app's.
    ///
    /// Two levels because both questions are real: one person alone turns the
    /// guard off everywhere, and a team that shares `develop` says so on the
    /// one folder that works that way.
    #[test]
    fn a_folder_guards_what_it_says_or_what_its_desk_says() {
        let read = |json: &str| {
            let cfg: Config = serde_json::from_str(json).expect("it reads as settings");
            let (desk, _) = cfg.resolve_desks();
            desk.into_iter()
                .next()
                .expect("there is one desk")
                .folders
                .into_iter()
                .map(|f| f.protect)
                .collect::<Vec<_>>()
        };

        // Nobody has said anything: the branches everybody shares
        let plain = read(r#"{"desks":[{"name":"W","folders":[{"cwd":"D:/a","tabs":[]}]}]}"#);
        assert_eq!(plain[0], vec!["main".to_string(), "master".to_string()]);

        // The project's answer reaches its folders that have not given one,
        // the folder that has keeps its own, and a folder of another project
        // -- or of none -- is not reached by it: a client's rules are the
        // client's repository's, not the desk's
        let mixed = read(
            r#"{"desks":[{"name":"W",
                "projects":[{"name":"acme","git":{"protect":["develop"]}}, {"name":"mine"}],
                "folders":[
                {"cwd":"D:/a","project":"acme","tabs":[]},
                {"cwd":"D:/b","project":"acme","protect":["release/*"," "],"tabs":[]},
                {"cwd":"D:/c","project":"acme","protect":[],"tabs":[]},
                {"cwd":"D:/d","project":"mine","tabs":[]},
                {"cwd":"D:/e","tabs":[]}]}]}"#,
        );
        assert_eq!(mixed[0], vec!["develop".to_string()], "say nothing and the project's answer applies");
        assert_eq!(mixed[1], vec!["release/*".to_string()], "say something and it is taken as said (spaces are not a name)");
        assert!(mixed[2].is_empty(), "an empty list is the answer 'guard nothing'");
        assert_eq!(mixed[3], vec!["main".to_string(), "master".to_string()], "a project that said nothing has the app's answer");
        assert_eq!(mixed[4], vec!["main".to_string(), "master".to_string()], "a folder in no project has the app's answer");

        // Alone on your own repository: nothing is guarded anywhere in the project
        let alone = read(
            r#"{"desks":[{"name":"W","projects":[{"name":"p","git":{"protect":[]}}],
                "folders":[{"cwd":"D:/a","project":"p","tabs":[]}]}]}"#,
        );
        assert!(alone[0].is_empty());
    }

    /// What the AI is told when it writes for a repository is that
    /// repository's: asked by the folder, it is the project's own prompt,
    /// and a folder of another project, or of none, gets the app's
    #[test]
    fn a_projects_prompts_reach_its_folders_and_no_other() {
        crate::i18n::init(Some("en"), &[crate::repo_root()]);
        // Absolute on the machine running this: a drive letter is a relative
        // path on Linux, and a folder written relative is joined to the app's
        // own, which is not the folder asked about
        let (a, b, c) = (crate::local_path("D:/a"), crate::local_path("D:/b"), crate::local_path("D:/c"));
        let cfg: Config = serde_json::from_value(serde_json::json!({"desks":[{"name":"W",
                "projects":[{"name":"acme","git":{"message_prompt":"In the client's way {diff}","protect":["trunk"]}},
                            {"name":"mine"}],
                "folders":[{"cwd":a,"project":"acme","tabs":[]},
                           {"cwd":b,"project":"mine","tabs":[]},
                           {"cwd":c,"tabs":[]}]}]}))
        .unwrap();
        let (desks, errs) = cfg.resolve_desks();
        assert!(errs.is_empty(), "{errs:?}");
        let desk = &desks[0];
        let standard = GitSpec::default().commit_prompt();
        assert_eq!(desk.git_of(std::path::Path::new(&a)).commit_prompt(), "In the client's way {diff}");
        assert_eq!(desk.git_of(std::path::Path::new(&b)).commit_prompt(), standard, "another project is not told the client's rules");
        assert_eq!(desk.git_of(std::path::Path::new(&c)).commit_prompt(), standard, "a folder in no project has the app's prompt");
        assert_eq!(desk.git_of_project("acme").protected(), vec!["trunk".to_string()]);
        assert_eq!(desk.git_of_project("nobody").commit_prompt(), standard, "a name nothing answers to is the app's answer");
    }

    /// How long to wait for a reply is the person's to set, and 0 means "as
    /// long as it takes".
    ///
    /// A limit is worth having: it is the only thing that tells "still working"
    /// apart from "never coming back". But one fixed number cannot serve both a
    /// cloud API that answers in seconds and a 27B thinking model on the
    /// machine next door, which took 320 seconds to answer "just say OK" — at
    /// the old fixed 180 it could never once finish, and said so in words
    /// ("timeout: global") that named neither the wait nor its length.
    /// The models a page is driven with in plain words: the tab's own, and
    /// for whatever the tab leaves unset, the app's deciding AI. A page nobody
    /// wrote down (opened by a script) has the app's
    #[test]
    fn a_page_is_driven_by_its_own_models_then_the_apps() {
        let cfg: Config = serde_json::from_str(
            r#"{"decide_ai": "jev/jev-latest",
                "desks": [
                  {"name": "A",
                   "folders": [{"tabs": [
                     {"id": "shop", "command": "browser https://example.com",
                      "choose_model": "laya/laya", "words_model": "ds/chat"},
                     {"id": "news", "command": "browser https://example.org"},
                     {"id": "term", "command": "cmd", "choose_model": "not/a-page"}]}]}]}"#,
        )
        .expect("the settings read");
        let (desks, _) = cfg.resolve_desks();
        let a = &desks[0];
        let app = app_words(&cfg);
        let shop = a.words_models_as(Some("shop"), &app, None);
        assert_eq!(shop.choose().as_deref(), Some("laya/laya"), "the tab's own choice");
        assert_eq!(shop.words().as_deref(), Some("ds/chat"));
        let news = a.words_models_as(Some("news"), &app, None);
        assert_eq!(news.choose().as_deref(), Some("jev/jev-latest"), "unset on the tab, the app's deciding AI");
        assert_eq!(news.words(), None, "nothing writes until an assistant AI does");
        assert_eq!(
            a.words_models_as(Some("term"), &app, None).choose().as_deref(),
            Some("jev/jev-latest"),
            "a terminal is no page, whatever it says"
        );
        assert_eq!(a.words_models_as(Some("opened-by-a-script"), &app, None), a.words_models_as(None, &app, None));
        let with = a.words_models_as(Some("news"), &app, Some("@claude"));
        assert_eq!((with.choose().as_deref(), with.words().as_deref()), (Some("jev/jev-latest"), Some("@claude")));
    }

    /// A page is ready when every AI it would be handed to was agreed to
    /// under its own name, whatever model of theirs is named, and asks again
    /// -- for the ones missing -- when one was not
    #[test]
    fn a_page_is_ready_when_each_of_its_ais_was_agreed_to() {
        let agreed = |rows: &[&str]| {
            rows.iter()
                .map(|r| (r.to_string(), vec![CONSENT_PAGES.to_string()]))
                .collect::<std::collections::BTreeMap<_, _>>()
        };
        let models = WordsModels { choose_model: Some("jev/jev-latest".into()), words_model: Some("oa/gpt".into()) };
        assert!(matches!(pages_gate_as(&models, &agreed(&["jev", "oa"])), PageGate::Ready { .. }));
        match pages_gate_as(&models, &agreed(&["jev"])) {
            PageGate::Consent { agree, .. } => assert_eq!(agree, vec!["oa".to_string()], "only what is missing is asked for"),
            _ => panic!("the page's writer was never agreed to"),
        }
        match pages_gate_as(&models, &agreed(&[])) {
            PageGate::Consent { agree, models } => {
                assert_eq!(agree, vec!["jev".to_string(), "oa".to_string()]);
                assert_eq!(models, "jev/jev-latest + oa/gpt");
            }
            _ => panic!("nothing agreed, nothing asked"),
        }
        // Agreed to pictures only: pages are a different question
        let pictures: std::collections::BTreeMap<String, Vec<String>> =
            [("jev".to_string(), vec![CONSENT_PICTURES.to_string()]), ("oa".to_string(), vec![CONSENT_PICTURES.to_string()])]
                .into();
        assert!(matches!(pages_gate_as(&models, &pictures), PageGate::Consent { .. }));
        // The same connection under two models is one agreement
        let same = WordsModels { choose_model: Some("oa/fast".into()), words_model: Some("oa/gpt".into()) };
        assert!(matches!(pages_gate_as(&same, &agreed(&["oa"])), PageGate::Ready { .. }));
        // An installed AI is agreed to by its own name, whatever model of it
        let installed = WordsModels { choose_model: Some("@claude/haiku".into()), words_model: Some("@claude".into()) };
        assert!(matches!(pages_gate_as(&installed, &agreed(&["@claude"])), PageGate::Ready { .. }));
        assert_eq!(pages_gate_as(&installed, &agreed(&[])).agree(), &["@claude".to_string()]);
    }

    /// Neither model chosen anywhere, or only one: the page is not driven,
    /// and the refusal says what is missing rather than asking for consent
    #[test]
    fn a_page_missing_a_model_is_refused_as_missing_a_model() {
        let cfg: Config = serde_json::from_str(
            r#"{"decide_ai": "x/y", "agreed": {"x": ["pages"]},
                "desks": [{"name": "A", "folders": [{"tabs": [{"id": "p", "command": "browser https://example.com"}]}]}]}"#,
        )
        .expect("the settings read");
        let desk = cfg.resolve_desks().0.remove(0);
        let p = desk.words_models_as(Some("p"), &app_words(&cfg), None);
        assert!(matches!(pages_gate_as(&p, &cfg.agreed), PageGate::NoModel));
        assert!(matches!(pages_gate_as(&WordsModels::default(), &cfg.agreed), PageGate::NoModel));
    }

    /// What neither the page nor the app names is the assistant AI's, the
    /// way a folder's name is. It is an AI like any other for the agreement
    #[test]
    fn what_nobody_chose_is_the_assistant_ais() {
        let cfg: Config = serde_json::from_str(
            r#"{"agreed": {"@claude": ["pages", "pictures"]},
                "desks": [{"name": "A", "folders": [{"tabs": [
                  {"id": "p", "command": "browser https://example.com"},
                  {"id": "q", "command": "browser https://example.org", "choose_model": "jev/jev-latest"}]}]}]}"#,
        )
        .expect("the settings read");
        let desk = cfg.resolve_desks().0.remove(0);
        let app = app_words(&cfg);
        assert_eq!(app, WordsModels::default(), "nothing chosen for the app");
        let p = desk.words_models_as(Some("p"), &app, Some("@claude"));
        assert_eq!((p.choose().as_deref(), p.words().as_deref()), (Some("@claude"), Some("@claude")));
        let q = desk.words_models_as(Some("q"), &app, Some("@claude"));
        assert_eq!(q.choose().as_deref(), Some("jev/jev-latest"), "a choice made stays made");
        assert_eq!(q.words().as_deref(), Some("@claude"));
        assert!(matches!(pages_gate_as(&p, &cfg.agreed), PageGate::Ready { .. }));
        let asked = pages_gate_as(&q, &cfg.agreed);
        assert_eq!(asked.agree(), &["jev".to_string()], "Jev was never agreed to, and Claude Code stays agreed");
        assert!(asked.why_here().is_some(), "the question is put beside the button");
        assert!(
            matches!(pages_gate_as(&desk.words_models_as(Some("p"), &app, None), &cfg.agreed), PageGate::NoModel),
            "no assistant AI, nothing to drive with"
        );
    }

    /// An agreement given in place lands in the settings file beside the
    /// ticks the settings screen writes, adds to what was agreed, and never
    /// takes anything away
    #[test]
    fn an_agreement_given_in_place_is_written_with_the_others() {
        let dir = std::env::temp_dir().join("shikisha-agreed-in-place");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        std::fs::write(&path, r#"{"language": "ja", "agreed": {"jev": ["pages"]}}"#).unwrap();
        assert!(save_agreed_at(&path, "@claude", CONSENT_PICTURES));
        assert!(save_agreed_at(&path, "jev", CONSENT_PAGES), "agreeing twice is still an agreement");
        assert!(!save_agreed_at(&path, "", CONSENT_PAGES), "nobody was agreed to");
        assert!(!save_agreed_at(&path, "jev", "everything"), "a kind this program does not ask about");
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(doc["agreed"]["jev"], serde_json::json!(["pages"]));
        assert_eq!(doc["agreed"]["@claude"], serde_json::json!(["pictures"]));
        assert_eq!(doc["language"], "ja", "other settings changed");
        let cfg: Config = serde_json::from_value(doc).unwrap();
        assert!(agreed_to(&cfg.agreed, "@claude", CONSENT_PICTURES));
        assert!(!agreed_to(&cfg.agreed, "@claude", CONSENT_PAGES));
        assert_eq!(consent_row("@claude/haiku"), "@claude");
        assert_eq!(consent_row(" jev/jev-latest "), "jev");
        assert_eq!(consent_row("ollama/user/model:tag"), "ollama");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The answer about a CLI's hook is written as the value it is, beside
    /// everything else the person wrote, and a second answer replaces the first
    #[test]
    fn the_answer_about_a_hook_is_written_as_its_value() {
        let dir = std::env::temp_dir().join("shikisha-agent-hooks-answer");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        std::fs::write(&path, r#"{"language": "ja", "agent_hooks": {"Claude Code": "on"}}"#).unwrap();
        assert!(save_agent_hook_at(&path, "Codex CLI", true));
        assert!(save_agent_hook_at(&path, "Claude Code", false), "changing one's mind");
        assert!(!save_agent_hook_at(&path, " ", true), "no CLI named");
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(doc["agent_hooks"], serde_json::json!({"Claude Code": "off", "Codex CLI": "on"}));
        assert_eq!(doc["language"], "ja", "other settings changed");
        let cfg: Config = serde_json::from_value(doc).unwrap();
        assert_eq!(cfg.agent_hooks.get("Codex CLI").map(String::as_str), Some(HOOK_ON));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A machine put on the bridge list once, taken off by its name alone, and
    /// the rest of the file left as it was written
    #[test]
    fn the_bridge_list_is_kept_by_machine_name() {
        let dir = std::env::temp_dir().join(format!("shikisha-bridges-{}", crate::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        std::fs::write(&path, r#"{"language": "ja", "bridges": ["build"]}"#).unwrap();
        assert!(save_bridge_at(&path, "vm", true));
        assert!(save_bridge_at(&path, "vm", true), "asked twice");
        assert!(!save_bridge_at(&path, " ", true), "no machine named");
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(doc["bridges"], serde_json::json!(["build", "vm"]));
        assert_eq!(doc["language"], "ja");
        assert!(save_bridge_at(&path, "build", false));
        assert!(save_bridge_at(&path, "vm", false));
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(doc.get("bridges").is_none(), "an empty list is no list: {doc}");
        assert_eq!(doc["bridges_declined"], serde_json::json!(["build", "vm"]));
        assert!(save_bridge_at(&path, "vm", true), "changing one's mind");
        let cfg: Config = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!((cfg.bridges, cfg.bridges_declined), (vec!["vm".to_string()], vec!["build".to_string()]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The answer about a CLI's hook on another machine is kept under that
    /// machine's name, beside the answers for this PC and the rest of the file
    #[test]
    fn the_answer_about_a_far_hook_is_kept_per_machine() {
        let dir = std::env::temp_dir().join("shikisha-far-hooks-answer");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        std::fs::write(&path, r#"{"language": "ja", "agent_hooks": {"Claude Code": "on"}}"#).unwrap();
        assert!(save_far_hook_at(&path, "build", "Claude Code", true));
        assert!(save_far_hook_at(&path, "build", "Codex CLI", false));
        assert!(save_far_hook_at(&path, "vm", "Claude Code", false));
        assert!(save_far_hook_at(&path, "build", "Claude Code", false), "changing one's mind");
        assert!(!save_far_hook_at(&path, " ", "Claude Code", true), "no machine named");
        assert!(!save_far_hook_at(&path, "build", " ", true), "no CLI named");
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(
            doc["far_hooks"],
            serde_json::json!({"build": {"Claude Code": "off", "Codex CLI": "off"}, "vm": {"Claude Code": "off"}})
        );
        assert_eq!(doc["agent_hooks"], serde_json::json!({"Claude Code": "on"}), "this PC's answer changed");
        let cfg: Config = serde_json::from_value(doc).unwrap();
        assert_eq!(cfg.far_hooks["vm"]["Claude Code"], HOOK_OFF);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_wait_for_a_reply_is_settable_and_zero_means_forever() {
        let resolved = |secs: Option<u64>| {
            let spec = ProviderSpec {
                base_url: "http://localhost:11434/v1".into(),
                timeout_sec: secs,
                ..Default::default()
            };
            provider_conn(&spec, &|_| None).expect("it resolves").timeout
        };
        assert_eq!(
            resolved(None),
            Some(std::time::Duration::from_secs(PROVIDER_TIMEOUT_DEFAULT_SEC)),
            "without a value, the default wait"
        );
        assert_eq!(
            resolved(Some(600)),
            Some(std::time::Duration::from_secs(600)),
            "it waits the number of seconds written"
        );
        assert_eq!(resolved(Some(0)), None, "0 waits forever (no limit)");
    }

    /// The download keeps its settings beside the exe, and must go on doing so.
    ///
    /// A Store copy has to put the person's config and logs under
    /// LOCALAPPDATA, because the folder it runs from is read-only to it. That
    /// belongs to the packaged copy alone: the download's promise is that the
    /// folder holds the settings -- copy it to another machine and they come
    /// along. A test run is never packaged, so this is the download's layout
    /// being asserted.
    #[test]
    fn the_portable_layout_keeps_the_settings_beside_the_exe() {
        assert!(!packaged(), "a test run should not be a packaged one");
        #[cfg(windows)]
        assert_eq!(root_dir(), exe_dir(), "the portable layout moved away from beside the exe");
    }

    #[test]
    fn what_ships_is_read_from_resources_inside_an_app_and_beside_the_program_elsewhere() {
        let root = std::env::temp_dir().join(format!("shikisha-shipped-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let macos = root.join("SHIKISHA-TERM.app").join("Contents").join("MacOS");
        let resources = root.join("SHIKISHA-TERM.app").join("Contents").join("Resources");
        std::fs::create_dir_all(&macos).unwrap();
        // A folder called MacOS that is not inside an app is just a folder
        assert_eq!(shipped_dir_for(&macos), macos, "no Resources beside it");
        std::fs::create_dir_all(&resources).unwrap();
        assert_eq!(shipped_dir_for(&macos), resources, "inside an .app");
        let plain = root.join("SHIKISHA-TERM");
        std::fs::create_dir_all(&plain).unwrap();
        assert_eq!(shipped_dir_for(&plain), plain, "an unpacked folder");
        let _ = std::fs::remove_dir_all(&root);
        for p in [logs_dir(), install_path("x")] {
            assert!(p.starts_with(root_dir()), "{p:?} went outside the program's folder");
        }
        assert!(state_path("x").starts_with(state_dir()));
    }

    /// A copy that runs from a folder of its own keeps its state in this
    /// machine's folder, one folder per copy; a copy already laid out there,
    /// or put somewhere on purpose, keeps it where it always did
    #[test]
    fn state_belongs_to_the_machine_unless_the_whole_copy_already_does() {
        let machine = std::path::Path::new(if cfg!(windows) { r"C:\Users\someone\AppData\Local" } else { "/home/someone/.local/share" });
        let synced = std::path::Path::new(if cfg!(windows) { r"D:\Synced\SHIKISHA-TERM" } else { "/home/someone/Synced/shikisha" });
        assert_eq!(
            state_dir_for(synced, Some(machine), false, "0123abcd"),
            machine.join("ShikishaTerm").join("state").join("0123abcd")
        );
        let inside = machine.join("SHIKISHA-TERM");
        assert_eq!(state_dir_for(&inside, Some(machine), false, "m"), inside.join("data"), "the Store's copy");
        assert_eq!(state_dir_for(synced, Some(machine), true, "m"), synced.join("data"), "SHIKISHA_HOME");
        assert_eq!(state_dir_for(synced, None, false, "m"), synced.join("data"), "a system with no such folder");
        // A folder whose name only begins like the machine's is not inside it
        let alike = std::path::PathBuf::from(format!("{}Other", machine.display()));
        assert_ne!(state_dir_for(&alike, Some(machine), false, "m"), alike.join("data"));
        // Two copies, two folders, and the same copy however it is spelled
        let other = synced.with_file_name("SHIKISHA-TERM-demo");
        assert_ne!(install_mark_of(synced), install_mark_of(&other));
        let spelled = std::path::PathBuf::from(format!("{}{}", synced.display(), std::path::MAIN_SEPARATOR));
        assert_eq!(state_home(&spelled), state_home(synced));
    }

    /// The first look copies what the program's `data` folder holds -- but not
    /// what stays with the program, nor the marks of a run -- and leaves the
    /// folder as it was, for another machine that shares it
    #[test]
    fn the_first_look_copies_the_state_and_leaves_the_old_folder() {
        let at = std::env::temp_dir().join(format!("shikisha-seed-{}", crate::random_hex(6)));
        let (root, dir) = (at.join("program"), at.join("machine").join("state").join("m"));
        let data = root.join("data");
        std::fs::create_dir_all(data.join("ai-accounts").join("one")).unwrap();
        std::fs::create_dir_all(data.join("backup").join("0.1.0")).unwrap();
        std::fs::create_dir_all(data.join("bin")).unwrap();
        for (name, text) in [
            ("conversations.db", "db"),
            ("conversations.db-wal", "wal"),
            ("remote-token", "secret"),
            ("version", "0.1.0"),
            ("running.lock", ""),
            ("api-42.sock", ""),
        ] {
            std::fs::write(data.join(name), text).unwrap();
        }
        std::fs::write(data.join("ai-accounts").join("one").join("auth"), "a").unwrap();
        // A folder left there unfinished is not taken for the copy's own
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("conversations.db"), "empty").unwrap();
        assert!(!taken_over(&dir));
        seed_state(&root, &dir);
        assert!(taken_over(&dir));
        assert_eq!(std::fs::read_to_string(dir.join("conversations.db")).unwrap(), "db", "the unfinished folder was taken for the copy's");
        let has = |n: &str| dir.join(n).exists();
        assert!(has("conversations.db") && has("conversations.db-wal") && has("remote-token"));
        assert!(dir.join("ai-accounts").join("one").join("auth").is_file(), "folders come whole");
        for n in ["version", "backup", "running.lock", "api-42.sock", "bin"] {
            assert!(!has(n), "{n} was copied");
        }
        assert_eq!(std::fs::read_to_string(dir.join(STATE_FOR)).unwrap(), root.display().to_string());
        assert!(data.join("remote-token").is_file(), "the old folder was emptied");
        // Only once: what this machine wrote since is not written over
        std::fs::write(dir.join("remote-token"), "newer").unwrap();
        seed_state(&root, &dir);
        assert_eq!(std::fs::read_to_string(dir.join("remote-token")).unwrap(), "newer");
        let left: Vec<String> = std::fs::read_dir(dir.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with(".unfinished-"))
            .collect();
        assert_eq!(left, ["m"], "a half-made folder was left beside it");
        let _ = std::fs::remove_dir_all(&at);
    }

    /// A `data` folder that cannot be read is not an empty one: nothing is
    /// marked as taken across, and the copy stays on it to try again
    #[test]
    fn a_data_folder_that_cannot_be_read_is_not_taken_for_an_empty_one() {
        let at = std::env::temp_dir().join(format!("shikisha-unread-{}", crate::random_hex(6)));
        let (root, dir) = (at.join("program"), at.join("machine").join("state").join("m"));
        std::fs::create_dir_all(&root).unwrap();
        // A file where the folder should be: read_dir fails, and not with NotFound
        std::fs::write(root.join("data"), "not a folder").unwrap();
        seed_state(&root, &dir);
        assert!(!taken_over(&dir), "an unreadable data folder was taken across as nothing");
        assert!(copy_state(&root.join("data"), &at).is_err());
        assert_eq!(copy_state(&at.join("nowhere"), &at), Ok(0), "no data folder at all is nothing to take");
        let _ = std::fs::remove_dir_all(&at);
    }

    /// Handed back for an older version: the `data` folder has what this
    /// machine wrote since, the state folder is no longer marked, and taking
    /// it across again brings what the older version wrote meanwhile
    #[test]
    fn handed_back_and_taken_again_nothing_is_lost_either_way() {
        let at = std::env::temp_dir().join(format!("shikisha-back-{}", crate::random_hex(6)));
        let (root, dir) = (at.join("program"), at.join("machine").join("state").join("m"));
        let data = root.join("data");
        std::fs::create_dir_all(data.join("ai-accounts").join("old")).unwrap();
        std::fs::write(data.join("remote-token"), "before").unwrap();
        seed_state(&root, &dir);
        assert!(taken_over(&dir));
        std::fs::write(dir.join("remote-token"), "with this version").unwrap();
        std::fs::create_dir_all(dir.join("ai-accounts").join("new")).unwrap();
        std::fs::remove_dir_all(dir.join("ai-accounts").join("old")).unwrap();
        // A journal the older run left beside its database, which this
        // machine's copy no longer has: read back, it would undo the database
        std::fs::write(data.join("conversations.db-wal"), "stale").unwrap();
        std::fs::write(data.join("version"), "0.1.0").unwrap();
        give_back(&dir, &data).unwrap();
        assert!(!data.join("conversations.db-wal").exists(), "a stale journal was left beside the database handed back");
        assert!(data.join("version").is_file(), "what stays with the program was taken away");
        assert!(!taken_over(&dir));
        assert_eq!(std::fs::read_to_string(data.join("remote-token")).unwrap(), "with this version");
        assert!(data.join("ai-accounts").join("new").is_dir() && !data.join("ai-accounts").join("old").exists(), "a folder goes whole");
        // The older version writes; this one starts again
        std::fs::write(data.join("remote-token"), "with the older one").unwrap();
        seed_state(&root, &dir);
        assert!(taken_over(&dir));
        assert_eq!(std::fs::read_to_string(dir.join("remote-token")).unwrap(), "with the older one");
        let beside: Vec<_> = std::fs::read_dir(dir.parent().unwrap()).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(beside.len(), 1, "the handed-back folder was left beside the new one: {beside:?}");
        let _ = std::fs::remove_dir_all(&at);
    }

    /// Where the case of a name is the name, two folders apart only by it
    /// are two copies with two state folders
    #[test]
    fn folders_apart_only_by_case_share_state_only_where_names_ignore_case() {
        let (a, b) = (std::path::Path::new("/opt/Desk"), std::path::Path::new("/opt/desk"));
        assert_eq!(state_mark_of(a) == state_mark_of(b), crate::FOLDERS_IGNORE_CASE);
        // Where case is ignored, the mark is the one the resident process
        // has always gone by
        if crate::FOLDERS_IGNORE_CASE {
            assert_eq!(state_mark_of(a), install_mark_of(a));
        }
    }

    /// A script pointed at the key file where it used to be still finds it,
    /// once it has moved; until then it is where the script says
    #[test]
    fn a_key_file_named_where_it_used_to_be_is_found() {
        let old = root_dir().join("data").join("api-token");
        assert_eq!(moved_state(&old), Some(state_dir().join("api-token")).filter(|p| *p != old));
        assert_eq!(moved_state(&root_dir().join("data").join("version")), None, "stays with the program");
        assert_eq!(moved_state(&root_dir().join("elsewhere").join("api-token")), None);
        let never = std::env::temp_dir().join(format!("shikisha-never-{}", crate::random_hex(6)));
        assert_eq!(moved_state(&never.join("data").join("api-token")), None, "a copy not taken across");
    }

    /// Where a copy on Linux keeps things, in each of the four situations it
    /// can be in. Asked of a made-up environment rather than this process's
    /// own, so the answer can be checked without the machine deciding it.
    #[test]
    #[cfg(unix)]
    fn an_installed_copy_writes_where_a_person_writes() {
        let unpacked = std::env::temp_dir().join(format!("shikisha-root-{}", crate::random_hex(6)));
        std::fs::create_dir_all(unpacked.join("config")).unwrap();
        let nothing = |_: &str| None;
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| {
                pairs
                    .iter()
                    .find(|(name, _)| *name == k)
                    .map(|(_, v)| std::ffi::OsString::from(*v))
            }
        };

        // Unpacked and run from its own folder: the settings beside it are its
        // own, which is the promise the download makes
        assert_eq!(unpacked_root(&unpacked, nothing), unpacked);

        // Installed: the program is root's and the person's things are not
        let bin = std::path::Path::new("/usr/local/bin");
        let (installed, conventional) = match cfg!(target_os = "macos") {
            // A Mac has one place for them, and no variable that moves it
            true => ("/home/dev/Library/Application Support/SHIKISHA-TERM", "/home/dev/Library/Application Support/SHIKISHA-TERM"),
            false => ("/home/dev/.local/share/shikisha", "/srv/things/shikisha"),
        };
        assert_eq!(unpacked_root(bin, env(&[("HOME", "/home/dev")])), std::path::PathBuf::from(installed));
        assert_eq!(
            unpacked_root(bin, env(&[("HOME", "/home/dev"), ("XDG_DATA_HOME", "/srv/things")])),
            std::path::PathBuf::from(conventional),
            "it ignored this machine's convention"
        );

        // Told outright, which is how two boxes run on one machine
        assert_eq!(
            unpacked_root(bin, env(&[("HOME", "/home/dev"), ("SHIKISHA_HOME", "/srv/box-2")])),
            std::path::PathBuf::from("/srv/box-2")
        );
        // And it wins even where a folder of settings is sitting right there
        assert_eq!(
            unpacked_root(&unpacked, env(&[("SHIKISHA_HOME", "/srv/box-2")])),
            std::path::PathBuf::from("/srv/box-2")
        );

        let _ = std::fs::remove_dir_all(&unpacked);
    }

    #[test]
    fn a_group_is_the_only_thing_that_says_where_work_happens() {
        let work = crate::local_path("D:/work/proj");
        let cfg: Config = serde_json::from_str(
            &r#"{"folders": [
                 {"name": "main", "cwd": "<work>",
                  "tabs": [{"name": "実装", "command": "claude"},
                           {"name": "レビュー", "command": "codex"}]},
                 {"name": "feature/login", "cwd": "scripts",
                  "tabs": [{"name": "実装", "command": "claude"}]}]}"#
                .replace("<work>", &work),
        )
        .unwrap();
        let desk = &cfg.resolve_desks().0[0];
        assert_eq!(desk.folders.len(), 2);
        assert_eq!(desk.tabs.len(), 3);
        // Everyone in a group works in the one folder -- the whole point, since
        // a reviewer pointed somewhere else reviews nothing
        assert_eq!(desk.cwd_of(&desk.tabs[0]), Some(work.clone().into()));
        assert_eq!(desk.cwd_of(&desk.tabs[1]), desk.cwd_of(&desk.tabs[0]));
        // Relative stays relative to the settings, so a folder of them travels
        assert_eq!(desk.cwd_of(&desk.tabs[2]), Some(root_dir().join("scripts")));
    }

    /// A desk written the old way, tabs beside the folders, keeps them
    /// when a folder is added: they go into the first folder, which is where
    /// launching already read them from, and the new folder comes after.
    #[test]
    fn adding_a_folder_to_the_old_shape_does_not_take_its_tabs() {
        let dir = std::env::temp_dir().join(format!("shikisha-legacy-{}", crate::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.json");
        std::fs::write(
            &file,
            r#"{"desks": [{"name": "orion", "tabs": [
                 {"name": "backend", "command": "claude"},
                 {"name": "frontend", "command": "codex"}]}]}"#,
        )
        .unwrap();

        let fresh = crate::local_path("D:/work/fresh");
        append_folder_at(&file, "orion", None, Path::new(&fresh), None, &Start::Same, None).unwrap();

        let text = std::fs::read_to_string(&file).unwrap();
        let raw: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert!(raw["desks"][0].get("tabs").is_none(), "the old location is still there: {text}");
        let cfg: Config = serde_json::from_str(&text).unwrap();
        let desk = &cfg.resolve_desks().0[0];
        assert_eq!(desk.folders.len(), 2, "the original tabs' container, plus the one added: {text}");
        assert_eq!(desk.folders[0].cwd, None, "the original tabs stay in the app's folder");
        assert_eq!(desk.folders[1].cwd.as_deref(), Some(Path::new(&fresh)));
        let in_folder = |g: usize| desk.tabs.iter().filter(|t| t.folder == g).count();
        assert_eq!(in_folder(0), 2, "the original tabs are not in their original container: {text}");
        assert_eq!(in_folder(1), 0, "tabs moved into the added folder: {text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Writing down "work on another branch too", and reading it back the way
    /// launching would.
    #[test]
    fn another_folder_is_written_with_the_same_faces() {
        let dir = std::env::temp_dir().join(format!("shikisha-append-{}", crate::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.json");
        let proj = crate::local_path("D:/work/proj");
        let branch = crate::local_path("D:/work/proj.worktrees/feature/login");
        std::fs::write(
            &file,
            r#"{"max_chain": 7, "desks": [{"name": "Demo", "secrets_allow": ["x"],
                 "folders": [{"cwd": "<proj>", "tabs": [
                   {"name": "実装", "id": "coder", "command": "claude"},
                   {"name": "レビュー", "id": "rev", "command": "codex"}]}]}]}"#
                .replace("<proj>", &proj),
        )
        .unwrap();

        append_folder_at(
            &file,
            "Demo",
            Some(Path::new(&proj)),
            Path::new(&branch),
            Some("feature/login"),
            &Start::Same,
            None,
        )
        .unwrap();

        let cfg: Config = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        // Nothing else in the file was disturbed, including a key nobody read
        assert_eq!(cfg.max_chain, Some(7));
        assert_eq!(cfg.desks[0].secrets_allow, ["x"]);

        let desk = &cfg.resolve_desks().0[0];
        assert_eq!(desk.folders.len(), 2, "the original one, plus the one added");
        assert_eq!(desk.folders[0].cwd.as_deref(), Some(Path::new(&proj)));
        assert_eq!(desk.folders[1].name.as_deref(), Some("feature/login"));
        assert_eq!(desk.folders[1].cwd.as_deref(), Some(Path::new(&branch)));
        // The same faces, working in the new folder
        let names = |g: usize| {
            desk.tabs
                .iter()
                .filter(|t| t.folder == g)
                .map(|t| t.cfg.name.clone().unwrap_or_default())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(1), names(0));
        assert_eq!(names(1), ["実装", "レビュー"]);
        // Automation still has one name per tab: the copies are marked with the
        // folder they went to, while what is on screen stays readable
        let ids = desk
            .tabs
            .iter()
            .filter(|t| t.folder == 1)
            .map(|t| t.cfg.id.clone().unwrap_or_default())
            .collect::<Vec<_>>();
        assert_eq!(ids, ["coder@feature-login", "rev@feature-login"]);
        // ...and no two of them are the same, so automation can address each
        let all: Vec<String> = desk.tabs.iter().filter_map(|t| t.cfg.id.clone()).collect();
        let unique: std::collections::HashSet<&String> = all.iter().collect();
        assert_eq!(all.len(), unique.len(), "the names automation uses do not collide");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A folder can be made to run one AI, or nothing, instead of copying
    /// whatever its project runs.
    #[test]
    fn a_new_folder_runs_what_it_was_told_to() {
        let dir = std::env::temp_dir().join(format!("shikisha-start-{}", crate::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.json");
        std::fs::write(
            &file,
            r#"{"desks": [{"name": "Demo", "folders": [
                {"cwd": "D:/work/proj", "tabs": [{"name": "実装", "id": "coder", "command": "claude"}]}]}]}"#,
        )
        .unwrap();
        append_folder_at(
            &file,
            "Demo",
            Some(Path::new("D:/work/proj")),
            Path::new("D:/work/proj.worktrees/a-codex"),
            Some("a-codex"),
            &Start::One { name: "codex".into(), command: "codex --flag".into() },
            None,
        )
        .unwrap();
        append_folder_at(
            &file,
            "Demo",
            Some(Path::new("D:/work/proj")),
            Path::new("D:/work/proj.worktrees/quiet"),
            Some("quiet"),
            &Start::Nothing,
            None,
        )
        .unwrap();
        let cfg: Config = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let desk = &cfg.resolve_desks().0[0];
        assert_eq!(desk.folders.len(), 3);
        let in_folder = |g: usize| desk.tabs.iter().filter(|t| t.folder == g).collect::<Vec<_>>();
        let one = in_folder(1);
        assert_eq!(one.len(), 1, "just one AI");
        assert_eq!(one[0].cfg.name.as_deref(), Some("codex"));
        assert_eq!(one[0].cfg.command.argv(), ["codex", "--flag"]);
        assert!(in_folder(2).is_empty(), "it should start nothing, but there are tabs");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A tab is named where it is written down, not where it is read.
    ///
    /// A name worked out while reading is worked out again at the next start,
    /// from the order the tabs are in -- so closing one tab renamed the ones
    /// behind it, and everything that addresses a tab by name was addressing
    /// somebody else. This is the file itself being read, not the settings as
    /// the program resolves them, because that is the difference
    #[test]
    fn a_tab_added_to_the_settings_is_given_a_name_of_its_own() {
        let dir = std::env::temp_dir().join(format!("shikisha-named-{}", crate::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.json");
        // Spelled the way the machine running this spells it. A folder that
        // copies another finds it by `resolve_folder_cwd`, which makes a
        // relative path absolute against the install -- and `D:/work/proj` IS
        // relative anywhere without drives, so the written one and the asked
        // one stopped being the same folder and nothing was copied
        let proj = crate::local_path("D:/work/proj");
        let branch_at = |b: &str| crate::local_path(&format!("D:/work/proj.worktrees/{b}"));
        // A project folder whose tab was never given a name of its own
        std::fs::write(
            &file,
            format!(
                r#"{{"desks": [{{"name": "Demo", "folders": [
                {{"cwd": "{proj}", "tabs": [{{"name": "claude", "command": "claude"}}]}}]}}]}}"#
            ),
        )
        .unwrap();
        // Same faces, new branch: the copy is named, and so is the original it
        // was copied from, which is still nobody's
        append_folder_at(
            &file,
            "Demo",
            Some(Path::new(&proj)),
            Path::new(&branch_at("blue")),
            Some("blue"),
            &Start::Same,
            None,
        )
        .unwrap();
        // ...and one told what to run is named the same way
        append_folder_at(
            &file,
            "Demo",
            Some(Path::new(&proj)),
            Path::new(&branch_at("green")),
            Some("green"),
            &Start::One { name: "codex".into(), command: "codex".into() },
            None,
        )
        .unwrap();

        let doc: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let folders = doc["desks"][0]["folders"].as_array().expect("folders");
        assert_eq!(folders.len(), 3);
        let names: Vec<&str> = folders[1..]
            .iter()
            .flat_map(|g| g["tabs"].as_array().expect("tabs"))
            .map(|t| t["id"].as_str().unwrap_or(""))
            .collect();
        assert_eq!(names.len(), 2, "both new folders have their tab: {names:?}");
        for n in &names {
            assert!(!n.is_empty(), "a tab was written down with no name: {names:?}");
            assert!(
                is_drawn_name(n) || n.contains('@'),
                "{n} is not a name this app hands out"
            );
        }
        let all = tab_ids_in(&doc["desks"][0]);
        assert_eq!(all.len(), 2, "two named tabs, and no two the same: {all:?}");
        // The tab that was already there is left as it was: naming it now
        // would be renaming it, and it is the settings file's own line
        assert!(folders[0]["tabs"][0].get("id").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The other road a tab reaches the settings by -- a conversation reopened
    /// from the Vault, a shell opened in a folder -- names it too
    #[test]
    fn a_tab_appended_by_itself_is_named_as_well() {
        let dir = std::env::temp_dir().join(format!("shikisha-append-{}", crate::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.json");
        // Spelled the way this machine spells it: the folder to add to is
        // found by `resolve_folder_cwd`, and a path with a drive on it is a
        // relative one anywhere that has no drives
        let proj = crate::local_path("D:/work/proj");
        std::fs::write(
            &file,
            format!(
                r#"{{"desks": [{{"name": "Demo", "folders": [
                {{"cwd": "{proj}", "tabs": [{{"name": "claude", "id": "coder", "command": "claude"}}]}}]}}]}}"#
            ),
        )
        .unwrap();
        let reopened = serde_json::json!({
            "name": "what we were saying", "command": "claude", "resume": "abc-123",
        });
        assert!(append_tab_at(&file, "Demo", reopened, Some(Path::new(&proj))));
        let doc: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let line = &doc["desks"][0]["folders"][0]["tabs"][1];
        let id = line["id"].as_str().unwrap_or("");
        assert!(!id.is_empty(), "it was written down with no name: {line}");
        assert_ne!(id, "coder", "it took the name of the tab already there");
        assert_eq!(line["resume"], "abc-123", "the rest of the line is left alone");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A settings file with one desk, one folder and one tab called `coder`,
    /// and the folder as this machine spells it
    fn one_desk() -> (std::path::PathBuf, std::path::PathBuf, String) {
        let dir = std::env::temp_dir().join(format!("shikisha-addtab-{}", crate::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.json");
        let proj = crate::local_path("D:/work/proj");
        std::fs::write(
            &file,
            serde_json::json!({"desks": [{"name": "Demo", "folders": [
                {"cwd": proj, "tabs": [{"name": "claude", "id": "coder", "command": "claude"}]}]}]})
            .to_string(),
        )
        .unwrap();
        (dir, file, proj)
    }

    /// Automation's road in: the answer is the name the tab went in under,
    /// drawn when none was written and kept when one was
    #[test]
    fn a_tab_added_answers_the_name_it_went_in_under() {
        let (dir, file, proj) = one_desk();
        let drawn = add_tab_at(&file, "Demo", serde_json::json!({"command": "codex"}), Some(Path::new(&proj)), None, NewFolder::Refused)
            .expect("added");
        assert!(is_drawn_name(&drawn), "{drawn} is not a name this app hands out");
        let kept = add_tab_at(&file, "Demo", serde_json::json!({"command": "codex", "id": "research"}), Some(Path::new(&proj)), None, NewFolder::Refused)
            .expect("added");
        assert_eq!(kept, "research");
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let ids: Vec<&str> = doc["desks"][0]["folders"][0]["tabs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["id"].as_str().unwrap_or(""))
            .collect();
        assert_eq!(ids, vec!["coder", drawn.as_str(), "research"], "both went into the one folder, in order");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A name another tab has is refused, and nothing is written: read back,
    /// it would have been moved aside to `-2`, and the caller would go on
    /// sending work to the tab that had it first
    #[test]
    fn a_name_already_taken_is_refused_and_nothing_is_written() {
        let (dir, file, proj) = one_desk();
        let before = std::fs::read_to_string(&file).unwrap();
        let said = add_tab_at(&file, "Demo", serde_json::json!({"command": "codex", "id": "coder"}), Some(Path::new(&proj)), None, NewFolder::Refused)
            .expect_err("a second coder");
        assert!(said.contains("coder"), "{said}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before, "the file was changed anyway");
        // The Vault's road is held to the same promise
        assert!(!append_tab_at(&file, "Demo", serde_json::json!({"command": "codex", "id": "coder"}), Some(Path::new(&proj))));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Automation adds only to a folder the desk has. The same folder spelled
    /// another way is that folder, and the line lands in its list rather than
    /// in a second one
    #[test]
    fn adding_to_an_archived_folder_is_refused_without_writing() {
        let (dir, file, proj) = one_desk();
        let mut doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        doc["desks"][0]["folders"][0]["parked"] = true.into();
        std::fs::write(&file, doc.to_string()).unwrap();
        let before = std::fs::read(&file).unwrap();
        for policy in [NewFolder::Refused, NewFolder::Allowed] {
            let result = add_tab_at(&file, "Demo", serde_json::json!({"command":"codex"}), Some(Path::new(&proj)), None, policy);
            assert!(result.is_err(), "an archived tab was reported as opened: {result:?}");
            assert_eq!(std::fs::read(&file).unwrap(), before);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn automation_adds_only_to_a_folder_the_desk_has() {
        let (dir, file, proj) = one_desk();
        let elsewhere = crate::local_path("D:/somewhere/else");
        let said = add_tab_at(&file, "Demo", serde_json::json!({"command": "codex"}), Some(Path::new(&elsewhere)), None, NewFolder::Refused)
            .expect_err("a folder the desk does not have");
        assert!(said.contains("else"), "{said}");
        let respelled = crate::respelled(&proj);
        add_tab_at(&file, "Demo", serde_json::json!({"command": "codex"}), Some(Path::new(&respelled)), None, NewFolder::Refused)
            .expect("the same folder, spelled another way");
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let folders = doc["desks"][0]["folders"].as_array().unwrap();
        if cfg!(windows) {
            assert_eq!(folders.len(), 1, "a second folder was made: {folders:?}");
            assert_eq!(folders[0]["tabs"].as_array().unwrap().len(), 2);
        }
        // The Vault's road may still start a folder
        assert!(append_tab_at(&file, "Demo", serde_json::json!({"command": "claude"}), Some(Path::new(&elsewhere))));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Two machines can each have a folder at the same path. Named, the
    /// machine decides which one the tab goes into; a machine with no such
    /// folder is refused rather than given a new one. Named none, it is this
    /// PC's folder of that path, wherever the others are in the list
    #[test]
    fn the_machine_named_decides_between_two_folders_at_one_path() {
        let dir = std::env::temp_dir().join(format!("shikisha-addtab-{}", crate::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.json");
        std::fs::write(
            &file,
            serde_json::json!({"desks": [{"name": "Demo", "folders": [
                {"cwd": "/home/user/proj", "host": "vm-a", "tabs": []},
                {"cwd": "/home/user/proj", "host": "vm-b", "tabs": []},
                {"cwd": "/home/user/proj", "tabs": []}]}]})
            .to_string(),
        )
        .unwrap();
        let far = Path::new("/home/user/proj");
        add_tab_at(&file, "Demo", serde_json::json!({"command": "codex"}), Some(far), Some("vm-b"), NewFolder::Refused)
            .expect("added on vm-b");
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let counts: Vec<usize> = doc["desks"][0]["folders"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["tabs"].as_array().unwrap().len())
            .collect();
        assert_eq!(counts, vec![0, 1, 0], "it went into the folder on the other machine");
        add_tab_at(&file, "Demo", serde_json::json!({"command": "codex"}), Some(far), None, NewFolder::Refused)
            .expect("added here");
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let counts: Vec<usize> = doc["desks"][0]["folders"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["tabs"].as_array().unwrap().len())
            .collect();
        assert_eq!(counts, vec![0, 1, 1], "a tab for this PC went into a machine's folder of the same path");
        let said = add_tab_at(&file, "Demo", serde_json::json!({"command": "codex"}), Some(far), Some("vm-c"), NewFolder::Refused)
            .expect_err("a machine with no such folder");
        assert!(said.contains("/home/user/proj"), "{said}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A drawn name is never one something else on the desk answers to, even
    /// when nearly every word is taken -- the draw gives up and walks instead
    #[test]
    fn a_drawn_name_is_one_nothing_else_answers_to() {
        let (adjectives, nouns) = (pet_adjectives(), pet_nouns());
        assert!(nouns.len() > 100, "the bag is too small to draw from: {}", nouns.len());
        assert!(adjectives.len() > 100, "too few words to put before them: {}", adjectives.len());
        // Every pair is taken: it has to come back with something all the same
        let mut used: std::collections::HashSet<String> =
            adjectives.iter().flat_map(|a| nouns.iter().map(move |n| format!("{a}-{n}"))).collect();
        let drawn = pet_id(&used);
        assert!(!used.contains(&drawn), "{drawn} is another tab's name");
        used.insert(drawn.clone());
        assert_ne!(pet_id(&used), drawn, "it handed out the same name twice");
    }

    /// Whether `n` is a name [`pet_id`] draws: an adjective, a hyphen, a noun
    fn is_drawn_name(n: &str) -> bool {
        n.split_once('-').is_some_and(|(a, b)| pet_adjectives().contains(&a) && pet_nouns().contains(&b))
    }

    /// A drawn name is two words, still one automation takes as it stands --
    /// `<@calm-otter>` is read whole, and the settings screen settles on it
    /// as it is
    #[test]
    fn a_drawn_name_is_two_words_automation_takes_whole() {
        for _ in 0..50 {
            let n = pet_id(&Default::default());
            assert!(is_drawn_name(&n), "{n}");
            assert_eq!(slug_id(&n), n, "{n} would be tidied into something else");
            assert_eq!(crate::asktab::named_in(&format!("ask <@{n}> this")), std::collections::HashSet::from([n.clone()]), "{n} is not read whole");
        }
        for w in pet_adjectives() {
            assert!((3..=6).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_lowercase()), "{w}");
            assert!(!NOT_A_TAB_ADJECTIVE.contains(&w), "{w}");
        }
    }

    /// A tab is who it is by its uid: a new one is drawn for every tab made,
    /// one worked out from a desk and a name is the same each time and never
    /// one that was drawn, and the shape tells a uid from a name
    #[test]
    fn a_uid_is_drawn_once_and_worked_out_the_same_every_time() {
        let a = new_tab_uid();
        assert!(is_tab_uid(&a), "{a}");
        assert_ne!(a, new_tab_uid(), "two tabs were made the same tab");
        assert_eq!(&a[14..15], "4", "a drawn uid is a random one");
        let d = derived_tab_uid("work", "tiger");
        assert!(is_tab_uid(&d), "{d}");
        assert_eq!(&d[14..15], "5", "a worked-out uid could be taken for a drawn one");
        assert_eq!(d, derived_tab_uid("work", "tiger"), "the same line read twice was two tabs");
        assert_ne!(d, derived_tab_uid("home", "tiger"), "two desks' tigers are one tab");
        assert_ne!(d, derived_tab_uid("work", "otter"));
        assert!(!is_tab_uid("tiger") && !is_tab_uid("calm-otter") && !is_tab_uid(&a.to_uppercase()));
        assert_eq!(desk_scope(Some(" work "), Some("Work")), "work");
        assert_eq!(desk_scope(Some(""), Some("Work")), "Work");
        assert_eq!(desk_scope(None, None), "");
    }

    /// Every tab line written with a uid by the carrying-forward is read as
    /// that uid, so nothing kept under it before the write is cut loose by it;
    /// a line that has one keeps it, and a second run changes nothing
    #[test]
    fn the_uids_written_are_the_ones_reading_gave() {
        let text = r#"{"desks":[
            {"name":"Work","id":"work","folders":[
                {"cwd":"D:/a","tabs":[{"name":"Claude","command":"claude","children":[{"command":"codex"}]},
                                      {"id":"kept","uid":"11111111-2222-4333-8444-555555555555","command":"claude"}]},
                {"cwd":"D:/b","tabs":[{"id":"tiger","command":"claude"}]}],
             "tabs":[{"id":"old","command":"bash"}]},
            {"name":"Home","folders":[{"tabs":[{"id":"tiger","command":"claude"}]}]}]}"#;
        let before: Config = serde_json::from_str(text).unwrap();
        let (read, _) = before.resolve_desks();
        let mut doc: serde_json::Value = serde_json::from_str(text).unwrap();
        fill_tab_uids(&mut doc);
        let after: Config = serde_json::from_value(doc.clone()).unwrap();
        let (again, _) = after.resolve_desks();
        let uids = |desks: &[Desk]| -> Vec<(String, String)> {
            desks.iter().flat_map(|d| d.tabs.iter().map(|t| (t.cfg.id.clone().unwrap(), t.cfg.uid.clone().unwrap()))).collect()
        };
        assert_eq!(uids(&read), uids(&again), "reading the written file gave other tabs");
        let all = uids(&again);
        assert_eq!(all.len(), 6);
        let set: std::collections::HashSet<_> = all.iter().map(|(_, u)| u.clone()).collect();
        assert_eq!(set.len(), all.len(), "two tabs are one: {all:?}");
        assert!(all.iter().any(|(_, u)| u == "11111111-2222-4333-8444-555555555555"), "a written uid was replaced");
        // Every line, children and the old shape included, says so now
        let w = &doc["desks"][0];
        for line in [&w["folders"][0]["tabs"][0], &w["folders"][0]["tabs"][0]["children"][0], &w["folders"][1]["tabs"][0], &w["tabs"][0]] {
            assert!(line["uid"].as_str().is_some_and(is_tab_uid), "{line}");
        }
        // A desk kept in a file of its own: the desk is given its uid here,
        // and its tabs are that file's to carry forward
        let mut side = serde_json::json!({"desks": [{"name": "Side", "file": "desks/side.json"}]});
        fill_tab_uids(&mut side);
        assert_eq!(side["desks"][0]["uid"], derived_desk_uid("Side"));
        assert!(side["desks"][0].get("folders").is_none(), "a desk kept in its own file was written into");
        let once = doc.clone();
        fill_tab_uids(&mut doc);
        assert_eq!(doc, once, "it changed the second time");
    }

    #[test]
    fn copied_uids_are_settled_in_the_same_order_on_read_and_save() {
        let uid = "11111111-2222-4333-8444-555555555555";
        for counts in [[1, 2], [2, 1], [2, 2], [1, 3], [3, 2]] {
            for archived in [false, true] {
                let desks: Vec<_> = counts.iter().enumerate().map(|(d, n)| {
                    let tabs: Vec<_> = (0..*n).map(|t| serde_json::json!({"id":format!("t{d}-{t}"),"uid":uid,"command":"sh"})).collect();
                    serde_json::json!({"name":format!("Desk {d}"),"id":format!("d{d}"),"folders":[{"parked":archived && d==0,"tabs":tabs}]})
                }).collect();
                let mut doc = serde_json::json!({"desks":desks});
                let read = |doc: &serde_json::Value| serde_json::from_value::<Config>(doc.clone()).unwrap().resolve_desks().0
                    .into_iter().flat_map(|d| d.tabs.into_iter().map(|t| (t.cfg.id.unwrap(), t.cfg.uid.unwrap()))).collect::<Vec<_>>();
                let before = read(&doc);
                fill_tab_uids(&mut doc);
                assert_eq!(read(&doc), before, "{counts:?}, archived={archived}");
                let once = doc.clone();
                fill_tab_uids(&mut doc);
                assert_eq!(doc, once);
            }
        }
    }

    #[test]
    fn saving_archived_folders_keeps_every_tabs_identity() {
        for archived in [0, 1] {
            for own_file in [false, true] {
                let holder = serde_json::json!({"name":"Work", "tabs":[{"id":"legacy","command":"sh"}], "folders":[
                    {"tabs":[{"id":"same","command":"sh","children":[{"command":"sh"}]}]},
                    {"tabs":[{"id":"same","command":"sh"},{"id":"kept","uid":"11111111-2222-4333-8444-555555555555","command":"sh"}]}
                ]});
                let mut expected = if own_file { holder.clone() } else { serde_json::json!({"desks":[holder.clone()]}) };
                fill_tab_uids(&mut expected);
                let mut doc = if own_file { holder } else { serde_json::json!({"desks":[holder]}) };
                let h = if own_file { &mut doc } else { &mut doc["desks"][0] };
                h["folders"][archived]["parked"] = serde_json::json!(true);
                fill_tab_uids(&mut doc);
                let once = doc.clone();
                fill_tab_uids(&mut doc);
                assert_eq!(doc, once, "a second save changed identity");
                let h = if own_file { &mut doc } else { &mut doc["desks"][0] };
                h["folders"][archived].as_object_mut().unwrap().remove("parked");
                assert_eq!(doc, expected, "restoring the folder changed a tab's identity");
            }
        }
    }

    /// Two tabs holding one uid -- a line copied by hand -- are two tabs on
    /// reading, the first keeping it, on one desk or across two
    #[test]
    fn a_copied_uid_is_not_two_tabs() {
        let u = "11111111-2222-4333-8444-555555555555";
        let text = format!(
            r#"{{"desks":[{{"name":"A","folders":[{{"tabs":[{{"id":"one","uid":"{u}","command":"claude"}},{{"id":"two","uid":"{u}","command":"claude"}}]}}]}},
                          {{"name":"B","folders":[{{"tabs":[{{"id":"one","uid":"{u}","command":"claude"}}]}}]}}]}}"#
        );
        let (desks, _) = serde_json::from_str::<Config>(&text).unwrap().resolve_desks();
        let got: Vec<String> = desks.iter().flat_map(|d| d.tabs.iter().map(|t| t.cfg.uid.clone().unwrap())).collect();
        assert_eq!(got[0], u);
        assert!(got[1] != u && got[2] != u && got[1] != got[2], "{got:?}");
    }

    /// Every desk and every project is somebody: written ones keep theirs,
    /// the rest work theirs out from how they are written -- the same answer
    /// the carrying-forward writes -- and no two are one
    #[test]
    fn desks_and_projects_are_who_they_are() {
        let u = "11111111-2222-4333-8444-555555555555";
        let text = format!(
            r#"{{"desks":[
                {{"name":"Work","id":"work","uid":"{u}","projects":[{{"name":"shop"}},{{"name":"cafe","uid":"{u}"}}]}},
                {{"name":"Work","projects":[{{"name":"shop"}}]}},
                {{"name":"Copy","uid":"{u}"}}]}}"#
        );
        let (desks, _) = serde_json::from_str::<Config>(&text).unwrap().resolve_desks();
        assert_eq!(desks[0].uid, u);
        assert_eq!(desks[1].uid, derived_desk_uid("Work"), "a desk with no uid works it out from what it is written as");
        assert_ne!(desks[2].uid, u, "a desk copied by hand is the same desk");
        let projects: Vec<String> = desks.iter().flat_map(|d| d.projects.iter().map(|p| p.uid.clone().unwrap())).collect();
        assert_eq!(projects[0], derived_project_uid("work", "shop"));
        assert_eq!(projects[1], u, "a written project uid was replaced");
        assert_eq!(projects[2], derived_project_uid("Work", "shop"), "two desks' projects of one name are one");
        let mut doc: serde_json::Value = serde_json::from_str(&text).unwrap();
        fill_tab_uids(&mut doc);
        assert_eq!(doc["desks"][1]["uid"], derived_desk_uid("Work"));
        assert_eq!(doc["desks"][0]["projects"][0]["uid"], derived_project_uid("work", "shop"));
        assert_eq!(doc["desks"][0]["projects"][1]["uid"], u, "a written uid was replaced");
    }

    /// A line copied by hand -- a desk, a project, a tab -- is given the same
    /// uid by every reading and by the saving that writes it down, and the
    /// same one wherever it stands: a desk added before it changes nothing
    #[test]
    fn a_copy_is_given_one_uid_and_it_is_written_down() {
        let (u, p, t) = (
            "11111111-2222-4333-8444-555555555555",
            "22222222-2222-4222-8222-222222222222",
            "33333333-3333-4333-8333-333333333333",
        );
        let copied = |before: &str| {
            format!(
                r#"{{"desks":[{before}
                {{"name":"Work","id":"work","uid":"{u}","projects":[{{"name":"shop","uid":"{p}"}}],"tabs":[{{"id":"a","command":"x","uid":"{t}"}},{{"id":"b","command":"x","uid":"{t}"}}]}},
                {{"name":"Work copy","id":"work-copy","uid":"{u}","projects":[{{"name":"shop","uid":"{p}"}}],"tabs":[{{"id":"a","command":"x","uid":"{t}"}}]}}]}}"#
            )
        };
        let read = |text: &str| -> Vec<(String, Vec<String>, Vec<String>)> {
            let (desks, _) = serde_json::from_str::<Config>(text).unwrap().resolve_desks();
            desks
                .into_iter()
                .filter(|d| d.id.starts_with("work"))
                .map(|d| (d.uid, d.projects.iter().map(|p| p.uid.clone().unwrap()).collect(), d.tabs.iter().map(|t| t.cfg.uid.clone().unwrap()).collect()))
                .collect()
        };
        let plain = read(&copied(""));
        assert_eq!(plain[0].0, u);
        assert_ne!(plain[1].0, u, "a desk copied by hand is the same desk");
        assert!(!uid_is_worked_out(&plain[1].0), "a copy is taken for a desk that was there before uids");
        assert_ne!(plain[1].1[0], p);
        assert_eq!(plain[0].2[0], t);
        let tabs: std::collections::HashSet<&String> = plain.iter().flat_map(|d| d.2.iter()).collect();
        assert_eq!(tabs.len(), 3, "two tabs are one: {plain:?}");
        // Wherever it stands
        assert_eq!(read(&copied(r#"{"name":"Before","id":"before"},"#)), plain, "a desk added before the copy changed who it is");
        // Saved, the file says what reading gave
        let mut doc: serde_json::Value = serde_json::from_str(&copied("")).unwrap();
        fill_tab_uids(&mut doc);
        assert_eq!(doc["desks"][1]["uid"], plain[1].0);
        assert_eq!(doc["desks"][1]["projects"][0]["uid"], plain[1].1[0]);
        assert_eq!(doc["desks"][0]["tabs"][1]["uid"], plain[0].2[1]);
        assert_eq!(doc["desks"][1]["tabs"][0]["uid"], plain[1].2[0]);
        assert_eq!(read(&doc.to_string()), plain, "read again, the file written gave other uids");
    }

    /// Two desks of one name: a change asked of the second, by who it is, is
    /// the second's -- by name it was the first's. A name still finds a desk
    /// for a caller that has only that
    #[test]
    fn a_desk_is_found_by_who_it_is_not_by_its_name() {
        let dir = crate::test_temp("desk-by-uid");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.json");
        let second = "22222222-2222-4222-8222-222222222222";
        // A drive letter is this PC's on Windows only: elsewhere "D:/a" reads
        // as the folder /a on a machine called D
        let a = crate::local_path("D:/a");
        std::fs::write(&file, format!(r#"{{"desks": [
            {{"name": "Work", "id": "work", "folders": [{{"cwd": "{a}", "tabs": []}}]}},
            {{"name": "Work", "id": "work-2", "uid": "{second}", "folders": [{{"cwd": "{a}", "tabs": []}}]}}]}}"#)).unwrap();
        rename_folder_at(&file, second, Path::new(&a), "mine").unwrap();
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert!(doc["desks"][0]["folders"][0].get("name").is_none(), "the first desk of the name was written");
        assert_eq!(doc["desks"][1]["folders"][0]["name"], "mine");
        // Worked out, for a desk with none written
        rename_folder_at(&file, &derived_desk_uid("work"), Path::new(&a), "theirs").unwrap();
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(doc["desks"][0]["folders"][0]["name"], "theirs");
        // By name, as a script names it
        rename_folder_at(&file, "Work", Path::new(&a), "named").unwrap();
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(doc["desks"][0]["folders"][0]["name"], "named");
        // A folder on this PC is found however its path is spelled
        rename_folder_at(&file, second, Path::new(&crate::local_path("d:\\a\\")), "spelled").unwrap();
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(doc["desks"][1]["folders"][0]["name"], "spelled", "a folder spelled another way was not found");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Work that holds a project by who it is reaches it after a rename, and
    /// a project renamed into nothing is not made again under a name nobody
    /// gave it
    #[test]
    fn a_project_held_by_who_it_is_survives_a_rename() {
        let dir = crate::test_temp("project-by-uid");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.json");
        let shop = "33333333-3333-4333-8333-333333333333";
        std::fs::write(&file, format!(r#"{{"desks": [{{"name": "Demo", "id": "demo",
            "projects": [{{"name": "renamed", "uid": "{shop}"}}],
            "folders": [{{"cwd": "/srv/site", "host": "vm", "tabs": []}}]}}]}}"#)).unwrap();
        let home = ProjectHome { host: "vm".into(), at: "/srv/site".into(), ..Default::default() };
        set_project_home_at(&file, "demo", shop, &home, None).unwrap();
        set_folder_far_at(&file, "Demo", Path::new("/srv/site"), "vm", Some(shop), None).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let projects = doc["desks"][0]["projects"].as_array().unwrap();
        assert_eq!(projects.len(), 1, "a project was made again under its old name: {projects:?}");
        assert_eq!(projects[0]["homes"][0]["at"], "/srv/site");
        assert_eq!(doc["desks"][0]["folders"][0]["project"], "renamed", "the folder names the project by a uid or an old name");
        let gone = "44444444-4444-4444-8444-444444444444";
        assert!(set_project_home_at(&file, "demo", gone, &home, None).is_err(), "a project nobody has was made");
        assert!(set_folder_far_at(&file, "Demo", Path::new("/srv/site"), "vm", Some(gone), None).is_err());
        // A name is a project to be written down
        set_project_home_at(&file, "demo", "fresh", &home, None).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert!(doc["desks"][0]["projects"][1]["uid"].as_str().is_some_and(is_tab_uid), "a project written down now has no uid");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Only the places secrets are filed under by an id can be moved, each
    /// to its own kind
    #[test]
    fn only_a_desks_or_a_tabs_secrets_are_moved() {
        assert!(secrets_movable("work.", "home."));
        assert!(secrets_movable("ssh/work/", "ssh/home/"));
        assert!(secrets_movable("ssh/work/tiger/", "ssh/work/calm-otter/"));
        assert!(secrets_movable("notify/work/", "notify/home/"));
        assert!(!secrets_movable("work.", "work."));
        assert!(!secrets_movable("ssh/work/", "ssh/work/tiger/"), "a desk's connections into one tab's");
        assert!(!secrets_movable("provider/x/", "provider/y/"));
        assert!(!secrets_movable("", "x."));
        assert!(!secrets_movable("a.b.", "c."));
        assert!(!secrets_movable("work.", "ssh/work/"));
    }

    /// A tab added is a new tab: given a uid of its own, whatever it was
    /// handed; a worktree's copies are new tabs too
    #[test]
    fn a_tab_added_or_copied_is_somebody_new() {
        let (dir, file, proj) = one_desk();
        let u = "11111111-2222-4333-8444-555555555555";
        add_tab_at(&file, "Demo", serde_json::json!({"command": "codex", "uid": u}), Some(Path::new(&proj)), None, NewFolder::Refused)
            .expect("added");
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let line = doc["desks"][0]["folders"][0]["tabs"].as_array().unwrap().last().unwrap().clone();
        let uid = line["uid"].as_str().unwrap_or_default();
        assert!(is_tab_uid(uid) && uid != u, "it became the tab it was told it was: {line}");
        let copied = retag(serde_json::json!([{"id": "a", "uid": u, "command": "claude", "children": [{"uid": u, "command": "x"}]}]), "b");
        assert!(copied[0].get("uid").is_none() && copied[0]["children"][0].get("uid").is_none(), "{copied}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A settings file of its own, for the close-and-reopen tests
    fn tabs_file(tag: &str, body: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("shikisha-{tag}-{}", crate::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.json");
        std::fs::write(&file, body).unwrap();
        (dir, file)
    }

    fn read_desk(file: &Path) -> Desk {
        let cfg: Config = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        cfg.resolve_desks().0.remove(0)
    }

    #[test]
    fn organized_folders_keep_their_tabs_and_identity_through_restore() {
        let a = std::path::PathBuf::from(crate::local_path("D:/arrange/first"));
        let b = std::path::PathBuf::from(crate::local_path("D:/arrange/second"));
        let body = serde_json::json!({"desks":[{"name":"work", "folders":[
            {"cwd":a, "custom":{"keep":"me"}, "tabs":[{"id":"same", "command":"echo a", "children":[{"command":"echo child"}]}]},
            {"cwd":b, "tabs":[{"id":"same", "command":"echo b"}]}
        ]}]}).to_string();
        let (_dir, file) = tabs_file("arrange", &body);
        let before = read_desk(&file);
        let identities = |d: &Desk| d.tabs.iter().map(|t| (t.cfg.id.clone(), t.cfg.uid.clone())).collect::<Vec<_>>();
        arrange_folders_at(&file, &before.uid, std::slice::from_ref(&a), "pin").unwrap();
        arrange_folders_at(&file, &before.uid, std::slice::from_ref(&a), "archive").unwrap();
        let parked = read_desk(&file);
        assert!(parked.folders[0].keep_first && parked.folders[0].parked);
        assert_eq!(parked.tabs.len(), 1);
        assert_eq!(identities(&parked), identities(&before)[2..]);
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(doc["desks"][0]["folders"][0]["custom"]["keep"], "me");
        assert_eq!(doc["desks"][0]["folders"][0]["tabs"][0]["children"].as_array().unwrap().len(), 1);
        arrange_folders_at(&file, &before.uid, std::slice::from_ref(&b), "archive").unwrap();
        assert!(read_desk(&file).tabs.is_empty(), "archiving the last active folder launched a fallback tab");
        arrange_folders_at(&file, &before.uid, &[a.clone(), b], "restore").unwrap();
        assert_eq!(identities(&read_desk(&file)), identities(&before));
        arrange_folders_at(&file, &before.uid, &[a], "unpin").unwrap();
        assert!(!read_desk(&file).folders[0].keep_first);
    }

    #[test]
    fn folder_organization_is_atomic_and_host_scoped() {
        let body = serde_json::json!({"desks":[{"name":"work", "folders":[
            {"cwd":"/srv/app", "host":"one", "tabs":[]},
            {"cwd":"/srv/app", "host":"two", "tabs":[]}
        ]}]}).to_string();
        let (_dir, file) = tabs_file("arrange-host", &body);
        let key = |host| std::path::PathBuf::from(crate::uistate::place_key(Some(host), Path::new("/srv/app")));
        assert!(arrange_folders_at(&file, "work", &[key("one"), key("missing")], "pin").is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), body, "a rejected selection was partly saved");
        arrange_folders_at(&file, "work", &[key("two")], "archive").unwrap();
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert!(doc["desks"][0]["folders"][0].get("parked").is_none());
        assert_eq!(doc["desks"][0]["folders"][1]["parked"], true);
    }

    /// A worktree an AI made says which tab made it; one a person made says
    /// nothing, and is what an AI may never remove
    #[test]
    fn the_ai_that_made_a_folder_is_written_with_it() {
        let at = std::env::temp_dir().join("shikisha-made-folder");
        let body = serde_json::json!({"desks": [{"name": "work", "folders": [
            {"cwd": at.display().to_string(), "tabs": []}
        ]}]})
        .to_string();
        let (_dir, file) = tabs_file("made", &body);
        assert_eq!(read_desk(&file).folders[0].made_by, None);
        set_folder_made_by_at(&file, "work", &at, "otter").unwrap();
        assert_eq!(read_desk(&file).folders[0].made_by.as_deref(), Some("otter"));
    }

    /// A folder names itself from what its AIs are asked only while it asks
    /// to. An answer that arrives after a person named it is not written over
    /// what they wrote, and a person naming it takes the asking off
    #[test]
    fn a_written_name_goes_only_where_it_is_still_wanted() {
        let at = std::env::temp_dir().join("shikisha-label-folder");
        let body = serde_json::json!({"desks": [{"name": "work", "folders": [
            {"cwd": at.display().to_string(), "name": "mighty-gannet", "tabs": []}
        ]}]})
        .to_string();
        let (_dir, file) = tabs_file("label", &body);

        // Not asked for: nothing is written
        assert!(!write_folder_label_at(&file, "work", &at, "Login errors", "Show why sign-in failed").unwrap());
        assert_eq!(read_desk(&file).folders[0].name.as_deref(), Some("mighty-gannet"));

        set_folder_auto_label_at(&file, "work", &at, true).unwrap();
        let desk = read_desk(&file);
        assert!(desk.folders[0].auto_label);
        assert_eq!(desk.folders[0].summary, None);
        assert!(write_folder_label_at(&file, "work", &at, "Login errors", "Show why sign-in failed").unwrap());
        let desk = read_desk(&file);
        assert_eq!(desk.folders[0].name.as_deref(), Some("Login errors"));
        assert_eq!(desk.folders[0].summary.as_deref(), Some("Show why sign-in failed"));
        assert!(desk.folders[0].auto_label, "writing the name took the asking off");

        // A person names it: what they wrote stands, and nothing more is written
        rename_folder_at(&file, "work", &at, "My name").unwrap();
        let desk = read_desk(&file);
        assert!(!desk.folders[0].auto_label, "naming it by hand left Auto on");
        assert!(!write_folder_label_at(&file, "work", &at, "Another", "Something else").unwrap());
        let desk = read_desk(&file);
        assert_eq!(desk.folders[0].name.as_deref(), Some("My name"));
        assert_eq!(desk.folders[0].summary.as_deref(), Some("Show why sign-in failed"), "the summary written earlier was lost");
        assert!(!std::fs::read_to_string(&file).unwrap().contains("auto_label"), "Auto off is written as nothing at all");
    }

    /// The branch a folder is on is written where the folder came from, and
    /// the drawn name goes when the branch stops being it.
    ///
    /// The two are one write because a rename is one event. `drawn` is what
    /// says a name is still nobody's, and a folder that never had a source --
    /// settings written by hand -- gets no invented one
    #[test]
    fn a_folder_says_which_branch_it_is_on_and_whether_anybody_chose_it() {
        let at = std::env::temp_dir().join("shikisha-branch-folder");
        let body = serde_json::json!({"desks": [{"name": "work", "folders": [
            {"cwd": at.display().to_string(), "name": "mighty-gannet", "tabs": [],
             "source": {"origin": "https://example.invalid/x.git", "branch": "mighty-gannet", "base": "origin/main"}},
            {"cwd": at.join("by-hand").display().to_string(), "name": "by hand", "tabs": []}
        ]}]})
        .to_string();
        let (_dir, file) = tabs_file("branch", &body);

        set_folder_branch_at(&file, "work", &at, "mighty-gannet", Some("mighty-gannet")).unwrap();
        let desk = read_desk(&file);
        assert_eq!(desk.folders[0].drawn.as_deref(), Some("mighty-gannet"));
        assert!(
            matches!(&desk.folders[0].source, Source::Worktree { branch, base, .. }
                     if branch == "mighty-gannet" && base == "origin/main"),
            "the rest of where it came from was lost"
        );

        // Renamed: the folder is on the new branch, and no name here is
        // waiting to be written over any more
        set_folder_branch_at(&file, "work", &at, "yourname/login-fix", None).unwrap();
        let desk = read_desk(&file);
        assert_eq!(desk.folders[0].drawn, None, "a name that was chosen is still offered up");
        assert!(matches!(&desk.folders[0].source, Source::Worktree { branch, .. } if branch == "yourname/login-fix"));
        assert!(!std::fs::read_to_string(&file).unwrap().contains("\"drawn\""), "it is written as nothing at all");

        // A folder that says nothing about where it came from is left saying
        // nothing: half a source is worse than none
        let by_hand = at.join("by-hand");
        set_folder_branch_at(&file, "work", &by_hand, "whatever", Some("whatever")).unwrap();
        assert_eq!(read_desk(&file).folders[1].source, Source::Unknown);
    }

    /// The first-start setup's desk: written beside what the setup already
    /// saved, with its git account, and never over settings that have
    /// something a list of desks would hide
    #[test]
    fn the_first_desk_is_made_once_and_only_into_empty_settings() {
        let gh = GitAccountSpec { name: "gh".into(), method: Some(GH_METHOD.into()), ..Default::default() };
        let (_dir, file) = tabs_file("first-desk", r#"{"ai_engine": "codex", "yolo": true}"#);
        assert!(super::make_first_desk_at(&file, "DESK", std::slice::from_ref(&gh)), "no desk was written");
        let cfg: Config = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(cfg.ai_engine.as_deref(), Some("codex"), "what the setup saved was lost");
        let desk = read_desk(&file);
        assert_eq!((desk.name.as_str(), desk.id.as_str()), ("DESK", "desk"));
        // The account is the app's, and every desk -- this one included -- has it
        assert_eq!(cfg.git_accounts, vec![gh.clone()]);
        assert_eq!(desk.git_accounts, vec![gh.clone()]);
        assert!(desk.git_accounts[0].is_gh() && !desk.git_accounts[0].is_ssh());
        // A second time finds a desk there, and leaves it
        assert!(!super::make_first_desk_at(&file, "OTHER", &[]), "a desk was written over a desk");
        // Folders written the older way would be hidden by a list of desks
        let (_d2, loose) = tabs_file("first-desk-loose", r#"{"folders": [{"cwd": "C:/work"}]}"#);
        assert!(!super::make_first_desk_at(&loose, "DESK", &[]), "loose folders were hidden behind a desk");
        // Without gh there is no account to give it
        let (_d3, bare) = tabs_file("first-desk-bare", "{}");
        assert!(super::make_first_desk_at(&bare, "DESK", &[]));
        assert!(read_desk(&bare).git_accounts.is_empty());
    }

    /// A token account's token is the one in the store; a gh account never
    /// reads the store, and says how to sign in when it has nothing
    #[test]
    fn an_account_says_where_its_token_comes_from() {
        let token = GitAccountSpec { name: "work".into(), ..Default::default() };
        let look = |k: &str| (k == git_token_key("work")).then(|| " ghp_x ".to_string());
        assert_eq!(token.token(&look).as_deref(), Some("ghp_x"));
        let gh = GitAccountSpec { name: "gh".into(), method: Some("gh".into()), ..Default::default() };
        let never = |_: &str| -> Option<String> { panic!("a gh account read the secret store") };
        let _ = gh.token(&never);
        assert!(gh.no_token_said().contains("gh auth login"), "a signed-out gh account does not say how to sign in");
    }

    /// A path as the settings file spells it, which is JSON
    fn json_path(p: &str) -> String {
        p.replace('\\', "\\\\")
    }

    /// Closing one tab takes its line out and leaves everything else as the
    /// person wrote it; opening it again puts the same line back where it stood
    #[test]
    fn a_closed_tab_goes_back_where_it_stood() {
        let proj = crate::local_path("D:/work/proj");
        let (dir, file) = tabs_file(
            "close",
            &r#"{"max_chain": 7, "desks": [{"name": "Demo", "folders": [{"cwd": "<proj>", "tabs": [
                {"name": "実装", "id": "coder", "command": "claude", "locked": true},
                {"name": "レビュー", "id": "rev", "command": "codex"},
                {"name": "git", "command": "git"}]}]}]}"#
                .replace("<proj>", &json_path(&proj)),
        );
        let desk = read_desk(&file);
        let taken = take_tab_at(&file, "Demo", 0, &TabMark::of(&desk, &desk.tabs[0])).unwrap();
        assert_eq!(taken.path, vec![0]);
        assert_eq!(taken.line["locked"], serde_json::json!(true), "what was written on the tab was not kept");
        let after = read_desk(&file);
        assert_eq!(
            after.tabs.iter().map(|t| t.cfg.id.clone().unwrap_or_default()).collect::<Vec<_>>(),
            ["rev", "git"],
            "a different tab was taken out"
        );
        let raw: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(raw["max_chain"], serde_json::json!(7), "the rest of the settings were disturbed");

        let id = put_tab_back_at(&file, "Demo", &taken).unwrap();
        assert_eq!(id, "coder");
        let back = read_desk(&file);
        assert_eq!(back.tabs[0].cfg.id.as_deref(), Some("coder"), "it did not go back where it stood");
        assert!(back.tabs[0].cfg.locked);
        assert_eq!(back.tabs.len(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Copies of a folder's tabs share their names and commands. Closing the
    /// one in the second folder must not take the first folder's
    #[test]
    fn a_copy_in_another_folder_is_not_mistaken_for_the_one_closed() {
        let a = crate::local_path("D:/work/proj");
        let b = crate::local_path("D:/work/proj.worktrees/login");
        let (dir, file) = tabs_file(
            "close-copy",
            &r#"{"desks": [{"name": "Demo", "folders": [
                {"cwd": "<a>", "tabs": [{"name": "AI", "command": "claude"}]},
                {"cwd": "<b>", "tabs": [{"name": "AI", "command": "claude"}]}]}]}"#
                .replace("<a>", &json_path(&a))
                .replace("<b>", &json_path(&b)),
        );
        let desk = read_desk(&file);
        // Asked for by a position that has gone stale -- the file lost a line
        // above it since it was read. The folder still tells the two apart
        let taken = take_tab_at(&file, "Demo", 0, &TabMark::of(&desk, &desk.tabs[1])).unwrap();
        assert_eq!(taken.folder.as_deref(), Some(b.as_str()));
        let after = read_desk(&file);
        assert_eq!(after.tabs.len(), 1);
        assert_eq!(after.tabs[0].folder, 0, "the tab in the other folder was taken out");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A tab's children stay when it closes. The indent is only how they are
    /// drawn, and closing one tab is not closing three
    #[test]
    fn closing_a_tab_leaves_its_children_in_its_place() {
        let (dir, file) = tabs_file(
            "close-kids",
            r#"{"desks": [{"name": "Demo", "folders": [{"tabs": [
                {"name": "親", "id": "lead", "command": "claude", "children": [
                    {"name": "子1", "id": "k1", "command": "codex"},
                    {"name": "子2", "id": "k2", "command": "codex"}]},
                {"name": "隣", "id": "next", "command": "claude"}]}]}]}"#,
        );
        let desk = read_desk(&file);
        let taken = take_tab_at(&file, "Demo", 0, &TabMark::of(&desk, &desk.tabs[0])).unwrap();
        assert!(taken.line.get("children").is_none(), "the children went with it");
        let after = read_desk(&file);
        assert_eq!(
            after.tabs.iter().map(|t| (t.cfg.id.clone().unwrap_or_default(), t.depth)).collect::<Vec<_>>(),
            [("k1".to_string(), 0), ("k2".to_string(), 0), ("next".to_string(), 0)],
            "the children did not move up into its place"
        );
        // A child closes from inside its parent, and goes back there
        let (dir2, file2) = tabs_file(
            "close-kid",
            r#"{"desks": [{"name": "Demo", "folders": [{"tabs": [
                {"name": "親", "id": "lead", "command": "claude", "children": [
                    {"name": "子1", "id": "k1", "command": "codex"},
                    {"name": "子2", "id": "k2", "command": "codex"}]}]}]}]}"#,
        );
        let desk = read_desk(&file2);
        let taken = take_tab_at(&file2, "Demo", 2, &TabMark::of(&desk, &desk.tabs[2])).unwrap();
        assert_eq!(taken.path, vec![0, 1]);
        put_tab_back_at(&file2, "Demo", &taken).unwrap();
        let back = read_desk(&file2);
        assert_eq!(back.tabs[2].cfg.id.as_deref(), Some("k2"));
        assert_eq!(back.tabs[2].depth, 1, "it did not go back under its parent");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    /// Opened again after another tab took its name: it comes back under a
    /// name of its own, and the tab that never left keeps the one it has
    #[test]
    fn a_reopened_tab_does_not_take_a_name_from_the_tab_that_stayed() {
        let (dir, file) = tabs_file(
            "reopen-name",
            r#"{"desks": [{"name": "Demo", "folders": [{"tabs": [
                {"name": "AI", "id": "coder", "command": "claude"}]}]}]}"#,
        );
        let desk = read_desk(&file);
        let taken = take_tab_at(&file, "Demo", 0, &TabMark::of(&desk, &desk.tabs[0])).unwrap();
        // Somebody adds a tab of the same name in the meantime
        let mut raw: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        raw["desks"][0]["folders"][0]["tabs"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"name": "AI", "id": "coder", "command": "claude"}));
        std::fs::write(&file, raw.to_string()).unwrap();

        let id = put_tab_back_at(&file, "Demo", &taken).unwrap();
        assert_eq!(id, "coder-2");
        let back = read_desk(&file);
        assert_eq!(back.tabs[0].cfg.id.as_deref(), Some("coder-2"));
        assert_eq!(back.tabs[1].cfg.id.as_deref(), Some("coder"), "the tab that stayed was renamed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A tab whose folder was closed in the meantime brings the folder back
    #[test]
    fn a_reopened_tab_brings_its_folder_back() {
        let a = crate::local_path("D:/work/a");
        let b = crate::local_path("D:/work/b");
        let (dir, file) = tabs_file(
            "reopen-folder",
            &r#"{"desks": [{"name": "Demo", "folders": [
                {"cwd": "<a>", "tabs": [{"name": "A", "id": "a", "command": "claude"}]},
                {"cwd": "<b>", "tabs": [{"name": "B", "id": "b", "command": "claude"}]}]}]}"#
                .replace("<a>", &json_path(&a))
                .replace("<b>", &json_path(&b)),
        );
        let desk = read_desk(&file);
        let taken = take_tab_at(&file, "Demo", 1, &TabMark::of(&desk, &desk.tabs[1])).unwrap();
        with_folders(&file, "Demo", |folders| {
            folders.remove(1);
            Ok(())
        })
        .unwrap();
        put_tab_back_at(&file, "Demo", &taken).unwrap();
        let back = read_desk(&file);
        assert_eq!(back.folders.len(), 2, "the folder did not come back");
        assert_eq!(back.folders[1].cwd.as_deref(), Some(Path::new(&b)));
        assert_eq!(back.tabs[1].cfg.id.as_deref(), Some("b"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Settings that never made a desk are read as one called DEFAULT, and a
    /// tab in them closes like any other
    #[test]
    fn a_tab_closes_in_settings_with_no_list_of_desks() {
        let (dir, file) = tabs_file(
            "close-flat",
            r#"{"tabs": [{"name": "one", "command": "claude"}, {"name": "two", "command": "codex"}]}"#,
        );
        let desk = read_desk(&file);
        assert_eq!(desk.name, "DEFAULT");
        take_tab_at(&file, &desk.name, 1, &TabMark::of(&desk, &desk.tabs[1])).unwrap();
        let after = read_desk(&file);
        assert_eq!(after.tabs.len(), 1);
        assert_eq!(after.tabs[0].cfg.name.as_deref(), Some("one"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A settings file halfway through an edit is not an empty one, and a
    /// change written over it would throw the rest of it away
    #[test]
    fn a_settings_file_that_cannot_be_read_is_not_written_over() {
        let broken = r#"{"desks": [{"name": "Demo","#;
        let (dir, file) = tabs_file("close-broken", broken);
        let mark = TabMark { id: Some("x".into()), uid: None, name: None, argv: vec![], folder: None };
        assert!(take_tab_at(&file, "Demo", 0, &mark).is_err());
        assert!(append_folder_at(&file, "Demo", None, Path::new("x"), None, &Start::Nothing, None).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), broken, "the file was written over");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A worktree made on another machine is written down as being on it.
    ///
    /// It was written as a folder here: its tabs started on this machine, in a
    /// path that only exists over there, running the AIs copied from the
    /// folder it was cut from.
    #[test]
    fn a_folder_made_on_another_machine_is_written_as_being_there() {
        let dir = std::env::temp_dir().join(format!("shikisha-there-{}", crate::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.json");
        std::fs::write(
            &file,
            r#"{"hosts": [{"name": "bench", "at": "ssh://me@example.test:22", "project": "/srv/proj"}],
                "desks": [{"name": "Demo", "folders": [
                {"cwd": "D:/work/proj", "tabs": [{"name": "実装", "id": "coder", "command": "claude"}]}]}]}"#,
        )
        .unwrap();
        append_folder_at(
            &file,
            "Demo",
            Some(Path::new("D:/work/proj")),
            Path::new("/srv/proj.branches/login"),
            Some("login"),
            &Start::Same,
            Some("bench"),
        )
        .unwrap();
        append_folder_at(
            &file,
            "Demo",
            Some(Path::new("D:/work/proj")),
            Path::new("/srv/proj.branches/quiet"),
            Some("quiet"),
            &Start::Nothing,
            Some("bench"),
        )
        .unwrap();
        append_folder_at(
            &file,
            "Demo",
            Some(Path::new("D:/work/proj")),
            Path::new("/srv/proj.branches/ai"),
            Some("ai"),
            &Start::One { name: "claude".into(), command: "claude".into() },
            Some("bench"),
        )
        .unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        let cfg: Config = serde_json::from_str(&text).unwrap();
        let desk = &cfg.resolve_desks().0[0];
        assert_eq!(desk.folders.len(), 4, "{text}");
        let there = &desk.folders[1];
        assert_eq!(there.host.as_ref().map(|h| h.name.as_str()), Some("bench"), "the machine is not written: {text}");
        assert!(matches!(there.source, Source::Unknown), "the far folder was given a source to rebuild it from here: {text}");
        let in_folder = |g: usize| desk.tabs.iter().filter(|t| t.folder == g).collect::<Vec<_>>();
        let one = in_folder(1);
        assert_eq!(one.len(), 1, "there should be one terminal: {text}");
        assert_eq!(one[0].cfg.name.as_deref(), Some("bench"), "the AI's name went on a plain terminal: {text}");
        assert!(in_folder(2).is_empty(), "it should start nothing, but there are tabs");
        let opts = crate::desk::tab_options(&one[0].cfg, Some(there));
        assert!(opts.remote.is_some(), "a tab in the far folder starts on this machine");
        assert_eq!(opts.remote_run, None, "a plain terminal has nothing to type");
        // A machine given an AI opens on it: one tab, the AI's, typed into
        // the terminal there
        let ai = in_folder(3);
        assert_eq!(ai.len(), 1, "there should be one tab, the AI's: {text}");
        assert_eq!(ai[0].cfg.name.as_deref(), Some("claude"), "{text}");
        assert_eq!(ai[0].cfg.command.argv(), vec!["claude".to_string()], "{text}");
        let opts = crate::desk::tab_options(&ai[0].cfg, Some(&desk.folders[3]));
        assert_eq!(opts.remote_run.as_deref(), Some("claude"), "the AI is not typed into the far terminal");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A worktree on a server takes the tabs of the server's checkout it is
    /// cut from -- its AI and its terminals there -- the way a worktree here
    /// takes its checkout's. With no such folder on the desk, a shell there
    #[test]
    fn a_worktree_on_a_server_takes_the_tabs_of_the_checkout_there() {
        let dir = crate::test_temp("same-as-far");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.json");
        std::fs::write(&file, r#"{"hosts": [{"name": "bench", "at": "ssh://me@bench"}],
          "desks": [{"name": "Demo", "folders": [
            {"cwd": "/srv/proj/", "host": "bench",
             "tabs": [{"name": "claude", "id": "ai", "command": "claude"}, {"name": "sh", "id": "sh", "command": "sh"}]}]}]}"#).unwrap();
        let start = Start::SameAs(std::path::PathBuf::from("/srv/proj"));
        append_folder_at(&file, "Demo", None, Path::new("/srv/proj-work"), Some("work"), &start, Some("bench")).unwrap();
        let start = Start::SameAs(std::path::PathBuf::from("/srv/other"));
        append_folder_at(&file, "Demo", None, Path::new("/srv/other-work"), Some("other"), &start, Some("bench")).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        let cfg: Config = serde_json::from_str(&text).unwrap();
        let desk = &cfg.resolve_desks().0[0];
        let in_folder = |g: usize| desk.tabs.iter().filter(|t| t.folder == g).map(|t| t.cfg.command.argv().join(" ")).collect::<Vec<_>>();
        assert_eq!(in_folder(1), vec!["claude", "sh"], "the checkout's tabs were not taken: {text}");
        assert_eq!(in_folder(2), vec![FAR_SHELL], "with no checkout on the desk, not a shell there: {text}");
        let ids: Vec<_> = desk.tabs.iter().filter_map(|t| t.cfg.id.clone()).collect();
        let unique: std::collections::HashSet<_> = ids.iter().collect();
        assert_eq!(unique.len(), ids.len(), "the copies share the checkout's ids: {ids:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A tab added to a folder on another machine with its command left
    /// empty is that machine's shell, as the settings say -- it was written
    /// down and never shown. On this PC an empty command is still nothing
    #[test]
    fn an_empty_command_on_another_machine_is_its_shell() {
        let text = r#"{
          "hosts": [{"name": "vm", "kind": "e2b"}],
          "desks": [{"name": "D", "folders": [
            {"cwd": "/home/user/p", "host": "vm", "sandbox": "i-1",
             "tabs": [{"name": "コマンド", "id": "hare", "command": ""},
                      {"name": "claude", "id": "ai", "command": "claude"}]},
            {"cwd": "D:/work/p", "tabs": [{"name": "empty", "command": ""}]}
          ]}]
        }"#;
        let cfg: Config = serde_json::from_str(text).unwrap();
        let desk = &cfg.resolve_desks().0[0];
        let far: Vec<_> = desk.tabs.iter().filter(|t| t.folder == 0).collect();
        assert_eq!(far[0].cfg.command.argv(), vec![FAR_SHELL.to_string()], "the empty tab is not the shell there");
        assert_eq!(far[1].cfg.command.argv(), vec!["claude".to_string()], "a written command was changed");
        let opts = crate::desk::tab_options(&far[0].cfg, Some(&desk.folders[0]));
        assert_eq!(opts.remote_run, None, "something is typed into the shell it is");
        let here: Vec<_> = desk.tabs.iter().filter(|t| t.folder == 1).collect();
        assert!(here[0].cfg.command.argv().is_empty(), "an empty tab on this PC was given something to run");
    }

    /// A tab waiting for somewhere to work is given a folder, and that is
    /// the whole of the fix: it is written where the tab's folder is written,
    /// and the next read starts it there.
    ///
    /// Both ways round, because the folder offered is usually one the desk
    /// already has -- and sometimes one it has never heard of, which it then
    /// gains rather than refusing the answer
    #[test]
    fn a_tab_with_nowhere_to_work_is_given_a_folder() {
        let dir = std::env::temp_dir().join(format!("shikisha-move-{}", crate::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.json");
        // Spelled the way this machine spells it: a settings file names real
        // folders, and the test is about finding the one that is already there
        let (proj, other) = (crate::local_path("D:/work/proj"), crate::local_path("D:/work/other"));
        std::fs::write(
            &file,
            format!(
                r#"{{"desks": [{{"name": "W", "folders": [
                {{"tabs": [{{"name": "aaa", "command": "sh", "id": "squid"}}]}},
                {{"cwd": "{}", "tabs": [{{"name": "sh", "command": "sh"}}]}}
            ]}}]}}"#,
                proj
            ),
        )
        .unwrap();
        let read = |at: &Path| {
            let cfg: Config = serde_json::from_str(&std::fs::read_to_string(at).unwrap()).unwrap();
            cfg.resolve_desks().0.remove(0)
        };
        let desk = read(&file);
        let ft = desk.tabs.first().expect("there is no tab");
        assert!(desk.folder_of(ft).and_then(|f| f.cwd.as_ref()).is_none(), "it starts with a folder");

        // Into a folder the desk already has: it joins that one, and no second
        // folder of the same path turns up beside it
        let mark = TabMark::of(&desk, ft);
        move_tab_to_folder_at(&file, "W", 0, &mark, Path::new(&proj)).unwrap();
        let desk = read(&file);
        assert_eq!(desk.folders.len(), 2, "the desk grew a folder it already had");
        let moved = desk.tabs.iter().find(|t| t.cfg.name.as_deref() == Some("aaa")).expect("the tab is gone");
        assert_eq!(
            desk.folder_of(moved).and_then(|f| f.cwd.clone()),
            Some(std::path::PathBuf::from(&proj)),
            "the tab did not move"
        );

        // And into one it does not have, which it gains
        let mark = TabMark::of(&desk, moved);
        let written = desk.tabs.iter().position(|t| t.cfg.name.as_deref() == Some("aaa")).unwrap();
        move_tab_to_folder_at(&file, "W", written, &mark, Path::new(&other)).unwrap();
        let desk = read(&file);
        let moved = desk.tabs.iter().find(|t| t.cfg.name.as_deref() == Some("aaa")).expect("the tab is gone");
        assert_eq!(
            desk.folder_of(moved).and_then(|f| f.cwd.clone()),
            Some(std::path::PathBuf::from(&other)),
            "a folder the desk did not have was refused instead of added"
        );
        assert_eq!(desk.tabs.len(), 2, "the tab was copied rather than moved");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A folder on another machine is named the way that machine names it,
    /// and found by that name: said about, put beside its project's other
    /// folders there, and taken off the list
    #[test]
    fn a_folder_on_another_machine_is_found_by_its_own_path() {
        let dir = std::env::temp_dir().join(format!("shikisha-far-{}", crate::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.json");
        let here = crate::local_path("D:/work/site");
        std::fs::write(
            &file,
            r#"{"desks": [{"name": "Demo", "id": "demo", "folders": [
                {"cwd": "/home/user/site", "host": "vm", "project": "site", "tabs": []},
                {"cwd": "<here>", "tabs": []},
                {"cwd": "/home/user/site-login", "host": "vm", "tabs": []}]}]}"#
                .replace("<here>", &json_path(&here)),
        )
        .unwrap();
        assert_eq!(resolve_folder_cwd("/home/user/site"), std::path::PathBuf::from("/home/user/site"));
        set_folder_far_at(&file, "Demo", Path::new("/home/user/site-login"), "vm", Some("site"), Some("isb2")).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let folders = doc["desks"][0]["folders"].as_array().unwrap();
        assert_eq!(folders[1]["cwd"], "/home/user/site-login", "it is not beside the project's checkout there");
        assert_eq!((folders[1]["project"].as_str(), folders[1]["sandbox"].as_str()), (Some("site"), Some("isb2")));
        let taken = take_folder_at(&file, "Demo", Path::new("/home/user/site-login")).unwrap();
        assert!(taken.is_some(), "a folder over there is not found by its own path");
        let home = ProjectHome { host: "vm".into(), at: "/home/user/site".into(), sandbox: Some("isb1".into()), ..Default::default() };
        set_project_home_at(&file, "demo", "site", &home, Some("D:/work/site")).unwrap();
        set_project_home_at(&file, "demo", "site", &ProjectHome { sandbox: Some("isb3".into()), ..home }, None).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let p = &doc["desks"][0]["projects"][0];
        assert_eq!(p["at"], "D:/work/site", "a project written down now loses its checkout here");
        assert_eq!(p["homes"], serde_json::json!([{ "host": "vm", "at": "/home/user/site", "sandbox": "isb3" }]), "one machine holds two checkouts");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Two machines with the same path are two folders: one named by its
    /// place key is taken off the list alone, renamed alone, and put back
    /// beside the other. A bare path, from a page older than place keys, is
    /// still the first folder of that path
    #[test]
    fn folders_of_the_same_path_on_two_machines_are_told_apart() {
        let dir = crate::test_temp("same-path-two-machines");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.json");
        std::fs::write(&file, r#"{"desks": [{"name": "Demo", "id": "demo", "folders": [
            {"cwd": "/home/ubuntu/app", "host": "staging", "tabs": []},
            {"cwd": "/home/ubuntu/app", "host": "production", "tabs": []},
            {"cwd": "/home/ubuntu/other", "host": "production", "tabs": []}]}]}"#).unwrap();
        let key = |h: &str| std::path::PathBuf::from(crate::uistate::place_key(Some(h), Path::new("/home/ubuntu/app")));
        let hosts = || -> Vec<String> {
            let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
            doc["desks"][0]["folders"].as_array().unwrap().iter().map(|f| format!("{}:{}", f["host"].as_str().unwrap_or(""), f["cwd"].as_str().unwrap_or(""))).collect()
        };
        rename_folder_at(&file, "Demo", &key("production"), "prod").unwrap();
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!((doc["desks"][0]["folders"][0].get("name"), doc["desks"][0]["folders"][1]["name"].as_str()), (None, Some("prod")), "the staging folder was renamed");
        let taken = take_folder_at(&file, "Demo", &key("production")).unwrap().expect("production's folder is not found by its key");
        assert_eq!(hosts(), vec!["staging:/home/ubuntu/app", "production:/home/ubuntu/other"], "staging's folder was taken off instead");
        put_folder_back_at(&file, "Demo", &taken).unwrap();
        assert_eq!(hosts().len(), 3, "a folder of the same path on another machine kept it from going back");
        assert!(take_folder_at(&file, "Demo", &key("nowhere")).unwrap().is_none(), "a key naming no machine of the list found a folder");
        let bare = take_folder_at(&file, "Demo", Path::new("/home/ubuntu/app")).unwrap();
        assert!(bare.is_some_and(|(at, _)| at == 0), "a bare path is not the first folder of that path");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A worktree whose folder would not delete can be put back in the list
    /// as it was, where it was, tabs and all -- and only once
    #[test]
    fn a_folder_taken_off_the_list_goes_back_where_it_was() {
        let dir = std::env::temp_dir().join(format!("shikisha-putback-{}", crate::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.json");
        let proj = crate::local_path("D:/work/proj");
        let login = crate::local_path("D:/work/proj.branches/login");
        let other = crate::local_path("D:/work/other");
        std::fs::write(
            &file,
            r#"{"desks": [{"name": "Demo", "folders": [
                {"cwd": "<proj>", "tabs": [{"name": "a", "command": "claude"}]},
                {"cwd": "<login>", "name": "login", "tabs": [{"name": "b", "command": "codex"}]},
                {"cwd": "<other>", "tabs": []}]}]}"#
                .replace("<proj>", &json_path(&proj))
                .replace("<login>", &json_path(&login))
                .replace("<other>", &json_path(&other)),
        )
        .unwrap();
        let before: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let taken = take_folder_at(&file, "Demo", Path::new(&login))
            .unwrap()
            .expect("the folder is in the list");
        assert_eq!(taken.0, 1);
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(!text.contains("login"), "it is still in the list: {text}");

        put_folder_back_at(&file, "Demo", &taken).unwrap();
        let after: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(after, before, "it did not come back as it was, where it was");
        // Twice is still once
        put_folder_back_at(&file, "Demo", &taken).unwrap();
        let again: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(again, before, "put back twice, it is in the list twice");
        // A folder that is not in the list takes nothing
        assert!(take_folder_at(&file, "Demo", Path::new(&crate::local_path("D:/nowhere"))).unwrap().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A folder standing somewhere else keeps everything it said about itself,
    /// and the desk will not hold the same folder twice
    #[test]
    fn a_folder_told_to_work_elsewhere_keeps_its_name_and_its_tabs() {
        let dir = std::env::temp_dir().join(format!("shikisha-move-{}", crate::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.json");
        let was = crate::local_path("D:/server/soj_main");
        // Another place, said the way every other path in these tests is
        // said. Written as another DRIVE once, which is a true story on this
        // machine and nothing anywhere else: `local_path` folds D: away and
        // leaves E: standing, so on a system without drive letters the folder
        // was told to move to a path that is not one, and the move was refused
        let now = crate::local_path("D:/elsewhere/soj_main");
        let other = crate::local_path("D:/work/other");
        std::fs::write(
            &file,
            r##"{"desks": [{"name": "Demo", "folders": [
                {"cwd": "<was>", "name": "server", "color": "#123456",
                 "tabs": [{"name": "a", "command": "claude"}]},
                {"cwd": "<other>", "tabs": []}]}]}"##
                .replace("<was>", &json_path(&was))
                .replace("<other>", &json_path(&other)),
        )
        .unwrap();
        move_folder_at(&file, "Demo", Path::new(&was), Path::new(&now)).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        let g = &v["desks"][0]["folders"][0];
        assert_eq!(
            g["cwd"].as_str().map(resolve_folder_cwd),
            Some(std::path::PathBuf::from(&now)),
            "it did not move: {text}"
        );
        assert_eq!(g["name"].as_str(), Some("server"), "it lost its name: {text}");
        assert_eq!(g["color"].as_str(), Some("#123456"), "it lost its colour: {text}");
        assert_eq!(g["tabs"].as_array().map(Vec::len), Some(1), "it lost its tabs: {text}");
        // Onto a folder the desk already holds is refused, and nothing moves
        let before = std::fs::read_to_string(&file).unwrap();
        assert!(
            move_folder_at(&file, "Demo", Path::new(&now), Path::new(&other)).is_err(),
            "one desk took the same folder twice"
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before, "a refused move still wrote");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Deleting a worktree git knows and the desk never listed must not be
    /// refused for being the desk's last folder. It is not on the desk at all
    #[test]
    fn a_folder_that_is_not_on_the_list_is_not_the_last_one() {
        let dir = std::env::temp_dir().join(format!("shikisha-last-{}", crate::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.json");
        let only = crate::local_path("D:/work/proj");
        let found = crate::local_path("D:/work/proj.branches/login");
        std::fs::write(
            &file,
            r#"{"desks": [{"name": "Demo", "folders": [{"cwd": "<only>", "tabs": []}]}]}"#
                .replace("<only>", &json_path(&only)),
        )
        .unwrap();
        assert!(
            take_folder_at(&file, "Demo", Path::new(&found)).unwrap().is_none(),
            "a folder that was never on the list was taken off it"
        );
        // The one that IS the last is still refused
        assert!(
            take_folder_at(&file, "Demo", Path::new(&only)).is_err(),
            "the desk was left with no folders at all"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_config_saved_by_a_windows_editor_still_loads() {
        // Notepad and PowerShell both write a BOM when told "UTF-8". Before
        // this, such a config parsed as nothing and the app silently ran on
        // whatever config.json it found next — looking, to the person who had
        // just edited theirs, as though the edit had not taken
        let cfg: Config =
            serde_json::from_str(without_bom("\u{feff}{\"max_chain\": 7}")).unwrap();
        assert_eq!(cfg.max_chain, Some(7));
    }

    #[test]
    fn secret_store_roundtrips_and_never_reveals_values() {
        let dir = std::env::temp_dir().join("shikisha-secrets-test");
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("secrets.json");
        let about = |desc: &str| SecretMeta { desc: desc.into(), ..Default::default() };

        // Register in plaintext -> the list shows what it is for, never the value
        upsert_secret(&path, None, "blog.diary", &about("日記SaaSのログイン"), "hunter2秘密").unwrap();
        let list = list_secrets(&path, None).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].0, "blog.diary");
        assert_eq!(list[0].1.desc, "日記SaaSのログイン");
        assert!(!list[0].1.ai, "not open to the AI by default");
        assert!(list[0].1.urls.is_empty(), "not allowed into any site by default");
        // The value really is stored (retrievable via resolve_tokens)
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(raw.contains("hunter2秘密"), "the value was not saved");
        // But the value never appears in the listing API
        assert!(!format!("{list:?}").contains("hunter2"), "the value leaks into the list");

        // What it is for can be changed without typing the password again
        let opened = SecretMeta {
            ai: true,
            urls: vec!["https://github.com".into()],
            desc: "説明更新".into(),
            ..Default::default()
        };
        upsert_secret(&path, None, "blog.diary", &opened, "").unwrap();
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(raw.contains("hunter2秘密"), "the value was overwritten with nothing");
        let list = list_secrets(&path, None).unwrap();
        assert!(list[0].1.ai && list[0].1.urls == ["https://github.com"], "the use did not change");

        // ...but a name with nothing behind it is not filed at all
        assert!(upsert_secret(&path, None, "blog.nothing", &about("x"), "").is_err());

        upsert_secret(&path, None, "blog.github", &about("PAT"), "ghp_xxx").unwrap();
        let keys: Vec<String> = list_secrets(&path, None).unwrap().into_iter().map(|(k, _)| k).collect();
        assert_eq!(keys, vec!["blog.diary".to_string(), "blog.github".to_string()], "sorted");

        // Delete
        delete_secret(&path, None, "blog.github").unwrap();
        let keys: Vec<String> = list_secrets(&path, None).unwrap().into_iter().map(|(k, _)| k).collect();
        assert_eq!(keys, vec!["blog.diary".to_string()]);

        // With a master password set, it's saved encrypted
        upsert_secret(&path, Some("master"), "ssh/blog/prod/password", &about("暗号化テスト"), "topsecret")
            .unwrap();
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(crate::crypto::is_encrypted(&raw), "with a password, it is encrypted");
        assert!(!raw.contains("topsecret"), "after encryption the raw value is not visible");
        // With the correct password the list can be read; the value still doesn't appear
        let list = list_secrets(&path, Some("master")).unwrap();
        assert!(list.iter().any(|(k, _)| k == "ssh/blog/prod/password"));
        // A name that could be made to read as another one is refused
        for bad in ["../evil", ".hidden", "a..b", "trailing/", "sp ace", ""] {
            assert!(
                upsert_secret(&path, None, bad, &about("x"), "y").is_err(),
                "{bad} gets through"
            );
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A prompt not written is the default, a prompt written empty is empty,
    /// and the two are told apart by whether the key is there at all. An
    /// instruction an earlier version kept apart goes on the end of the
    /// default, as it was used.
    #[test]
    fn a_prompt_not_written_is_the_default_and_one_written_empty_is_empty() {
        let spec = |json: &str| serde_json::from_str::<GitSpec>(json).unwrap();
        let standard = crate::i18n::t("ai.commit.default_prompt");
        assert!(standard.contains("{diff}") && standard.contains("Assisted-by: {ai}"),
                "the default prompt does not show where the change and the AI's name go: {standard}");
        // The message comes back in the language the screen is in, unless a
        // project says otherwise: the instruction is in the default, in the
        // open, where a team that commits in English can take it out
        assert!(standard.contains("in {language}"), "the default prompt does not say which language: {standard}");
        assert!(crate::i18n::t("ai.pr.default_prompt").contains("in {language}"), "the pull request's default does not say which language");
        assert_eq!(spec("{}").commit_prompt(), standard);
        assert_eq!(spec(r#"{"message_prompt": ""}"#).commit_prompt(), "");
        assert_eq!(spec(r#"{"message_prompt": "mine {diff}"}"#).commit_prompt(), "mine {diff}");
        assert_eq!(spec(r#"{"message_hint": "Always in English."}"#).commit_prompt(),
                   format!("{standard}\n\nAlways in English."));
        assert_eq!(spec(r#"{"message_prompt": "", "message_hint": "old"}"#).commit_prompt(), "",
                   "a prompt written out is used over an old instruction");

        // Written empty stays in the file; not written is not in it
        let empty = serde_json::to_value(spec(r#"{"message_prompt": "", "pr_prompt": ""}"#)).unwrap();
        assert_eq!(empty["message_prompt"], "");
        assert_eq!(empty["pr_prompt"], "");
        let none = serde_json::to_value(spec("{}")).unwrap();
        assert!(none.get("message_prompt").is_none() && none.get("pr_prompt").is_none());
        assert!(crate::i18n::t("ai.pr.default_prompt").contains("{commits}"));
    }

    /// Each desk has its own notification destinations, automation doors,
    /// permission table and git settings -- and nothing of anybody else's
    /// underneath.
    ///
    /// The same keys written at the top of the file, where the app's own
    /// answer used to live, reach no desk at all: an answer a desk inherits
    /// until somebody thinks to take it away is how work's code ends up in a
    /// personal account.
    #[test]
    fn a_desk_has_its_own_and_nothing_of_the_apps() {
        let cfg: Config = serde_json::from_str(
            r#"{
                "primary_notify": "mine",
                "notify": {"mine": {"type":"slack","webhook":"https://example.com/a"}},
                "capabilities": {"allow_hosts": ["example.com"]},
                "automation_permissions": {"lua": {"ai": true}},
                "desks": [
                  {"name":"個人", "folders":[{"cwd":"."}]},
                  {"name":"会社",
                   "notify": {"work": {"type":"slack","webhook":"@notify/kaisha/work"}},
                   "primary_notify": " work ",
                   "capabilities": {"files": {"books": {"dir": "C:/books", "write": true}}},
                   "automation_permissions": {"write_path": {"ai": false}},
                   "projects": [{"name": "acme", "git": {"protect": ["main", "release/*"]}}],
                   "folders":[{"cwd":".", "project":"acme"}, {"cwd":".", "project":"acme", "protect":["nothing-else"]}]}
                ]
              }"#,
        )
        .unwrap();
        let (spaces, errs) = cfg.resolve_desks();
        assert!(errs.is_empty(), "{errs:?}");

        // Said nothing: has nothing
        let bare = &spaces[0];
        assert!(bare.notify.is_empty() && bare.primary_notify.is_none(), "it inherited the app's notification destinations");
        assert!(bare.capabilities.allow_hosts.is_empty(), "it inherited the app's allowed hosts");
        assert!(
            !crate::grants::Grants::new(bare.automation_permissions.clone()).allows("lua", crate::grants::Subject::Ai),
            "it inherited the app's permissions"
        );

        // Said its own: exactly that
        let work = &spaces[1];
        assert_eq!(work.primary_notify.as_deref(), Some("work"));
        assert_eq!(work.capabilities.files.keys().collect::<Vec<_>>(), vec!["books"]);
        assert!(
            !crate::grants::Grants::new(work.automation_permissions.clone()).allows("write_path", crate::grants::Subject::Ai)
        );
        // Its project's protected branches reach its folders, and a folder
        // with its own answer still has the last word
        assert_eq!(work.folders[0].protect, vec!["main".to_string(), "release/*".to_string()]);
        assert_eq!(work.folders[1].protect, vec!["nothing-else".to_string()]);

        // Its secrets are read through the store's door, by the names it wrote
        let store = |k: &str| match k {
            "notify/kaisha/work" => Some("https://hooks.example/work".to_string()),
            _ => None,
        };
        let dests = desk_notify(work, &store);
        assert!(
            matches!(&dests["work"], crate::notify::Destination::Slack { webhook } if webhook == "https://hooks.example/work")
        );
    }

    /// The model connections are the app's: one list for every desk, each
    /// key read through the store's door by the name written, and a
    /// connection with no address left out, since there is nothing to ask
    #[test]
    fn the_connections_are_the_apps_and_their_keys_are_read_by_name() {
        let cfg: Config = serde_json::from_str(
            r#"{
                "providers": {"claude": {"base_url":"https://work.example/v1", "api_key":"@provider/claude"},
                              "empty": {"api_key":"@provider/empty"}},
                "desks": [{"name":"個人", "providers": {"mine": {"base_url":"http://localhost:11434/v1"}}}, {"name":"会社"}]
              }"#,
        )
        .unwrap();
        let store = |k: &str| match k {
            "provider/claude" => Some("sk-work".to_string()),
            _ => None,
        };
        let conns = app_providers(&cfg, &store);
        assert_eq!(conns["claude"].headers.get("Authorization").map(String::as_str), Some("Bearer sk-work"));
        assert!(!conns.contains_key("empty"), "a connection with no address was kept");
        assert!(!conns.contains_key("mine"), "a connection written on a desk, from before, is read");
    }

    /// A desk written with none of these keys reads as a desk with none of
    /// these things.
    #[test]
    fn a_desk_without_the_keys_has_none_of_them() {
        let cfg: Config =
            serde_json::from_str(r#"{"desks":[{"name":"素","tabs":[]}]}"#).unwrap();
        let d = &cfg.desks[0];
        assert!(d.notify.is_empty() && d.primary_notify.is_none());
        assert!(d.capabilities.files.is_empty() && d.automation_permissions.is_empty());
        assert!(d.projects.is_empty(), "a project was written that nobody wrote");
    }

    /// A secrets file written before names meant anything is brought forward
    /// without anybody losing a password: the program's own credentials move
    /// behind a `/`, and everything a desk was allowed to use turns up
    /// under that desk's name
    #[test]
    fn an_older_secrets_file_is_brought_forward() {
        let dir = std::env::temp_dir().join("shikisha-secrets-migrate");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("secrets.json");
        std::fs::write(
            &path,
            r#"{"tokens":{"provider_deepseek":"sk-1","github":"ghp_2","private":"p3"},
                "descriptions":{"github":"PAT"}}"#,
        )
        .unwrap();
        let desk = |id: &str, allow: &[&str], all: bool| Desk {
            name: id.into(),
            id: id.into(),
            folders: Vec::new(),
            tabs: Vec::new(),
            automation: None,
            browsers: Vec::new(),
            secrets_allow: allow.iter().map(|s| s.to_string()).collect(),
            secrets_allow_all: all,
            stops: Vec::new(),
            ..Default::default()
        };
        let spaces = [desk("blog", &["github"], false), desk("shop", &[], true)];
        assert!(migrate_secrets(&path, None, &spaces).unwrap(), "nothing moved");

        let now: std::collections::HashMap<String, SecretMeta> =
            list_secrets(&path, None).unwrap().into_iter().collect();
        let mut names: Vec<&String> = now.keys().collect();
        names.sort();
        assert_eq!(
            names,
            [
                "blog.github",   // it said it could be used, so it goes to that desk
                "github",        // the original stays (it may never have said whose it was)
                "private",       // what no desk could use is left as it is
                "provider/deepseek",
                "shop.github",   // it also goes to a desk that allows everything
                "shop.private",
            ]
        );
        // What it was allowed to do carries over; where it may be typed does not,
        // because nothing ever recorded that
        assert!(now["blog.github"].ai, "it was usable from the AI, and got closed");
        assert!(now["blog.github"].urls.is_empty());
        assert_eq!(now["blog.github"].desc, "PAT", "the description was not carried over");
        // Values follow their names
        let raw = std::fs::read_to_string(&path).unwrap();
        let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(v["tokens"]["blog.github"], "ghp_2");
        assert_eq!(v["tokens"]["provider/deepseek"], "sk-1");
        assert!(v["tokens"].get("provider_deepseek").is_none(), "the old name is still there");

        // Running again changes nothing: the file says which shape it is in
        assert!(!migrate_secrets(&path, None, &spaces).unwrap(), "it ran a second time");
        let again = std::fs::read_to_string(&path).unwrap();
        assert_eq!(raw, again);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A stored password goes into a page only where it belongs, and only over
    /// a connection that proves the page is who it says. Without the second
    /// half, pointing `github.com` at another machine (a hosts file will do)
    /// would be enough to be handed the password
    #[test]
    fn a_secret_is_typed_only_into_the_place_it_belongs_to() {
        let at = |urls: &[&str]| SecretMeta {
            urls: urls.iter().map(|u| (*u).into()).collect(),
            ..Default::default()
        };

        // A whole site
        let m = at(&["https://github.com", "https://api.github.com"]);
        assert!(m.may_fill("https://github.com/login"));
        assert!(m.may_fill("https://GitHub.com/login"), "upper and lower case are the same site");
        assert!(m.may_fill("https://github.com/?next=/x"), "it does not look past ?");
        assert!(m.may_fill("https://api.github.com/"));
        assert!(!m.may_fill("https://gist.github.com/"), "it gets into another host");
        assert!(!m.may_fill("https://github.com.evil.example/"), "a prefix match gets through");
        assert!(!m.may_fill("http://github.com/login"), "it gets onto a path without a certificate");
        assert!(!m.may_fill("about:blank"));
        assert!(!m.may_fill(""));

        // Nothing listed means nowhere, not everywhere
        assert!(!SecretMeta::default().may_fill("https://github.com/login"));

        // A path is a prefix, and it ends at a slash
        let deep = at(&["https://example.com/api"]);
        assert!(deep.may_fill("https://example.com/api"));
        assert!(deep.may_fill("https://example.com/api/keys?x=1"));
        assert!(!deep.may_fill("https://example.com/apiary"), "it cut in the middle of a word");
        assert!(!deep.may_fill("https://example.com/"), "it spread to the whole site");
        // ...and saying "the whole site" out loud is the same as not saying it
        assert!(at(&["https://example.com/*"]).may_fill("https://example.com/anything"));

        // A star at the front covers the site and everything under it
        let sub = at(&["https://*.example.com"]);
        assert!(sub.may_fill("https://example.com/"), "the original site is excluded");
        assert!(sub.may_fill("https://dev.example.com/"));
        assert!(sub.may_fill("https://a.b.example.com/"));
        assert!(!sub.may_fill("https://example.com.evil.test/"), "adding to the end gets through");
        assert!(!sub.may_fill("https://notexample.com/"), "the part before the dot does not match");

        // A port written down has to match; left out it is the scheme's own
        assert!(at(&["https://example.com:8443"]).may_fill("https://example.com:8443/x"));
        assert!(!at(&["https://example.com:8443"]).may_fill("https://example.com/x"));
        assert!(at(&["https://example.com"]).may_fill("https://example.com:443/x"));

        // A plain connection is a place like any other, once it is written out
        let inside = at(&["http://intranet.local", "https://github.com"]);
        assert!(inside.may_fill("http://intranet.local/login"));
        assert!(!inside.may_fill("https://intranet.local/login"), "it differs from the path written");
        assert!(inside.may_fill("https://github.com/login"));
        assert!(!inside.may_fill("http://github.com/login"), "it gets through downgraded to plain text");
    }

    /// Armed credentials answer the site they belong to, and nobody else who
    /// asks while they are armed
    #[test]
    fn a_password_challenge_is_answered_only_for_its_own_site() {
        let sites = vec!["https://staging.example.com".to_string()];
        let ask = |source: &str, url: &str| serde_json::json!({
            "requestId": "1", "request": {"url": url},
            "authChallenge": {"source": source, "origin": "ignored", "scheme": "basic", "realm": "r"},
        });
        assert!(challenge_allowed(&sites, &ask("Server", "https://staging.example.com/admin")));
        assert!(!challenge_allowed(&sites, &ask("Server", "https://tracker.example.net/pixel.png")), "another site's picture on the page");
        assert!(!challenge_allowed(&sites, &ask("Proxy", "https://staging.example.com/admin")), "a proxy on the way");
        assert!(!challenge_allowed(&sites, &ask("Server", "http://staging.example.com/admin")), "the plain-text twin");
        assert!(!challenge_allowed(&[], &ask("Server", "https://staging.example.com/")), "no site named is nowhere");
        assert!(!challenge_allowed(&sites, &serde_json::json!({"requestId": "1"})), "a challenge that says nothing of itself");
    }

    /// A password prompt is answered for a whole site, so only an entry
    /// that allows a whole site can stand behind one
    #[test]
    fn only_a_whole_site_can_answer_a_password_prompt() {
        let sites: Vec<String> =
            ["https://a.example.com", "https://b.example.com/", "https://c.example.com/private", "http://d.local/x/*"].map(String::from).to_vec();
        assert_eq!(whole_sites(&sites), ["https://a.example.com", "https://b.example.com/"]);
        assert_eq!(whole_sites(&["https://e.example.com/*".to_string()]), ["https://e.example.com/*"], "/* is the whole site too");
        assert!(!site_allows(&whole_sites(&sites), "https://c.example.com/private/page"));
    }

    /// What is offered for deletion is only what nothing claims. Getting this
    /// wrong deletes a password somebody still needs, so each shape is asked
    /// for by name and anything unrecognised is left alone
    #[test]
    fn only_what_nothing_claims_is_offered_for_tidying() {
        let cfg: Config = serde_json::from_str(
            r#"{
              "providers": {"deepseek": {"base_url": "https://api.deepseek.com/v1"}},
              "desks": [
                {"name":"Blog","id":"blog","tabs":[
                   {"name":"prod","id":"prod","command":"ssh://me@example.com"}],
                 "notify": {"team": {"type":"slack","webhook":"@notify/blog/team"}}}
              ]
            }"#,
        )
        .unwrap();
        let keys: Vec<String> = [
            // claimed
            "blog.diary",
            "ssh/blog/prod/password",
            "ssh/blog/prod/passphrase",
            "provider/deepseek",
            "notify/blog/team",
            // nobody's
            "gone.diary",
            "ssh/gone/prod/password",
            "ssh/blog/gone/password",
            "provider/openai",
            "provider/blog/deepseek",
            "notify/old",
            // not this program's shape: never judged, never offered
            "something_a_person_made",
            "weird/shape/here",
        ]
        .iter()
        .map(|s| (*s).to_string())
        .collect();

        let mut left = orphan_secrets(&cfg, &keys);
        left.sort();
        assert_eq!(
            left,
            vec![
                "gone.diary",
                "notify/old",
                "provider/blog/deepseek",
                "provider/openai",
                "ssh/blog/gone/password",
                "ssh/gone/prod/password",
            ]
        );
    }

    /// The screen and the store ask the same question of a line, so what the
    /// screen refused cannot arrive by another door
    #[test]
    fn a_line_that_reaches_too_far_is_refused() {
        let ok = |u: &str| assert!(url_fault(u).is_none(), "{u} was refused: {:?}", url_fault(u));
        let no = |u: &str, why: &str| assert_eq!(url_fault(u), Some(why), "{u}");

        ok("https://example.com");
        ok("https://example.com/api");
        ok("https://example.com:8443/api");
        ok("https://*.example.com");
        ok("http://internal-dev.local");

        no("", "err.secret_url.empty");
        no("example.com", "err.secret_url.scheme");
        no("ftp://example.com", "err.secret_url.scheme");
        no("https://ex*.com", "err.secret_url.star_place");
        no("https://*example.com", "err.secret_url.star_place");
        no("https://*.*.com", "err.secret_url.star_place");
        // The whole internet with a shape
        no("https://*.com", "err.secret_url.star_wide");
        no("https://*.co.jp", "err.secret_url.star_wide");
        // Credentials in an address hide which host is really being asked for
        no("https://user@example.com", "err.secret_url.unreadable");
        no("https://exa mple.com", "err.secret_url.unreadable");

        // And a refused line does not quietly work anyway
        let bad = SecretMeta { urls: vec!["https://*.com".into()], ..Default::default() };
        assert!(!bad.may_fill("https://anything.com/"), "a line that should have been refused takes effect");
    }

    #[test]
    fn children_flatten_with_depth() {
        let cfg: Config = serde_json::from_str(
            r#"{"folders":[{"tabs":[
                {"name":"A","command":"a","children":[
                    {"name":"B","command":"b","locked":true},
                    {"name":"C","command":"c"}
                ]}
            ]}]}"#,
        )
        .unwrap();
        let (desk, errs) = cfg.resolve_desks();
        assert!(errs.is_empty());
        let tabs = &desk[0].tabs;
        assert_eq!(tabs.len(), 3, "parents and children are flattened");
        assert_eq!(tabs[0].depth, 0);
        assert_eq!(tabs[1].depth, 1);
        assert!(tabs[1].cfg.locked, "locked can be read");
        assert_eq!(tabs[2].cfg.name.as_deref(), Some("C"));
    }

    #[test]
    fn legacy_projects_path_falls_back_to_desks() {
        // An existing config pointing at the old name projects/ should still be
        // able to read desks/, and the other way round
        assert_eq!(
            data_path_candidates("projects/x.json"),
            ["projects/x.json", "desks/x.json"],
            "a projects/ path falls back to desks/"
        );
        assert_eq!(
            data_path_candidates("desks/x.json"),
            ["desks/x.json", "projects/x.json"]
        );
        // Anything else is only ever itself
        assert_eq!(data_path_candidates("scripts/x.lua"), ["scripts/x.lua"]);
    }

    #[test]
    fn a_remote_checkout_keeps_its_project_when_another_desk_uses_the_same_name() {
        let a = new_tab_uid();
        let b = new_tab_uid();
        let cfg: Config = serde_json::from_value(serde_json::json!({
            "hosts": [{"name": "server", "at": "ssh://test@127.0.0.1:1"}],
            "desks": [
                {"id": "a", "uid": a, "name": "A", "projects": [{"name": "app", "homes": [{"host": "server", "at": "/repo/a"}]}],
                 "folders": [{"cwd": "/repo/a", "host": "server", "project": "app", "tabs": []}]},
                {"id": "b", "uid": b, "name": "B", "projects": [{"name": "app", "homes": [{"host": "server", "at": "/repo/b"}]}],
                 "folders": [{"cwd": "/repo/b", "host": "server", "project": "app", "tabs": []}]}
            ]
        })).unwrap();
        let at = std::path::PathBuf::from(crate::uistate::place_key(Some("server"), Path::new("/repo/b")));
        let by_place = cfg.project_of(None, &at).unwrap();
        let by_uid = cfg.project_of(Some(&b), &at).unwrap();
        assert_eq!(by_place.home_on("server").unwrap().at, "/repo/b");
        assert_eq!(by_uid.uid, by_place.uid);
        assert_eq!(by_uid.home_on("server").unwrap().at, "/repo/b");
        assert!(cfg.project_of(Some(&new_tab_uid()), &at).is_none());
        let mut shared_place = cfg;
        shared_place.desks[0].folders[0].cwd = Some("/repo/b".into());
        assert!(shared_place.project_of(None, &at).is_none(), "an ambiguous place silently picked the first desk");
        assert_eq!(shared_place.project_of(Some(&b), &at).unwrap().uid, by_uid.uid);
    }

    /// A relative path in the settings is found under the layout root, and a
    /// path that exists nowhere yet is placed there too -- not in the working
    /// folder, which for an installed copy started from the Start menu is
    /// System32
    #[test]
    fn a_written_path_is_found_under_the_root_and_made_there() {
        let stamp = format!("resolve-test-{}", std::process::id());
        let dir = root_dir().join(&stamp);
        std::fs::create_dir_all(&dir).unwrap();
        let rel = format!("{stamp}/on_done.lua");
        std::fs::write(root_dir().join(&rel), "").unwrap();
        assert_eq!(resolve_data_path(&rel), root_dir().join(&rel), "it is under the root but was not found");
        let _ = std::fs::remove_dir_all(&dir);

        let missing = format!("{stamp}-missing/scripts/new");
        assert_eq!(
            resolve_data_path(&missing),
            root_dir().join(&missing),
            "where something missing would go is not under the root"
        );
    }

    #[test]
    fn inline_desks_are_resolved() {
        let cfg: Config = serde_json::from_str(
            r#"{"desks":[
                {"name":"X","tabs":[{"name":"a","command":"a"}]},
                {"name":"Y","tabs":[{"name":"b","command":"b"}]}
            ]}"#,
        )
        .unwrap();
        let (desk, _) = cfg.resolve_desks();
        assert_eq!(desk.len(), 2);
        assert_eq!(desk[1].name, "Y");
    }

    #[test]
    fn missing_desk_file_is_reported_not_fatal() {
        let cfg: Config = serde_json::from_str(
            r#"{"desks":[
                {"name":"Bad","file":"desks/does-not-exist.json"},
                {"name":"Good","tabs":[{"name":"a","command":"a"}]}
            ]}"#,
        )
        .unwrap();
        let (desk, errs) = cfg.resolve_desks();
        assert_eq!(desk.len(), 1, "a broken definition is skipped and it carries on");
        assert_eq!(errs.len(), 1);
    }

    #[test]
    fn operate_defaults_match_the_baked_in_safety_net() {
        // A config with no `operate` block falls back to the historical limits and
        // the safe "stop" policy, so behavior is unchanged until the user opts in.
        let cfg: Config = serde_json::from_str(r#"{"desks":[]}"#).unwrap();
        assert_eq!(cfg.operate.max_rounds, 40);
        assert_eq!(cfg.operate.max_seconds, 900);
        assert_eq!(cfg.operate.max_tokens, 400_000);
        assert_eq!(cfg.operate.on_limit, "stop");
        assert_eq!(cfg.operate.settle_ms, 1800);
        assert_eq!(cfg.operate.confirm, "off");
    }

    #[test]
    fn operate_accepts_partial_overrides_and_unlimited_zeros() {
        // Only some fields set: the rest keep their defaults. 0 means "no limit".
        let cfg: Config =
            serde_json::from_str(r#"{"desks":[],"operate":{"max_rounds":0,"on_limit":"continue"}}"#)
                .unwrap();
        assert_eq!(cfg.operate.max_rounds, 0, "0 = unlimited rounds");
        assert_eq!(cfg.operate.on_limit, "continue");
        assert_eq!(cfg.operate.max_seconds, 900, "untouched field keeps its default");
    }
}

#[cfg(test)]
mod browser_kind_tests {
    use super::{
        Config, browser_url_of, is_app_panel, is_git_panel, is_sftp_panel, sftp_endpoint,
        ssh_endpoint,
    };

    /// Nothing the app draws itself is started as a program
    #[test]
    fn the_app_panels_are_not_programs() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(is_app_panel(&v(&["editor"])));
        assert!(is_app_panel(&v(&["Editor"])));
        assert!(is_app_panel(&v(&["git"])));
        assert!(is_app_panel(&v(&["sftp://user@example.com:22"])));
        assert!(is_app_panel(&v(&["browser", "https://example.com/"])));
        // A program that happens to share the word is still a program
        assert!(!is_app_panel(&v(&["editor", "notes.txt"])));
        assert!(!is_app_panel(&v(&["pwsh"])));
        assert!(!is_app_panel(&[]));
    }

    #[test]
    fn the_git_panel_is_the_word_on_its_own() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(is_git_panel(&v(&["git"])));
        assert!(is_git_panel(&v(&["GIT"])), "upper case is the same thing");
        // Somebody wanting a terminal that runs git keeps their terminal
        assert!(!is_git_panel(&v(&["git", "status"])));
        assert!(!is_git_panel(&v(&["gitk"])));
        assert!(!is_git_panel(&[]));
    }

    /// The default command a folder opens with: PowerShell unless something
    /// else is chosen, and a quoted program written apart from its arguments
    #[test]
    fn a_folder_opens_with_the_default_command() {
        use crate::config::{Start, command_value, default_shell_start};
        let (name, command) = crate::config::machine_shell();
        assert_eq!(default_shell_start(None), Start::One { name: name.clone(), command: command.clone() });
        if cfg!(windows) {
            assert_eq!((name.as_str(), command.as_str()), ("PowerShell", "powershell.exe"));
            assert!(matches!(default_shell_start(Some("cmd")), Start::One { command, .. } if command == "cmd.exe"));
            match default_shell_start(Some("gitbash")) {
                Start::One { name, command } => assert!(name == "Git Bash" && command.ends_with("--login -i") || command == "powershell.exe"),
                other => panic!("{other:?}"),
            }
        } else {
            // Windows' own choices name nothing here: this machine's shell
            assert!(command.starts_with('/') && command.ends_with(&name), "{name} {command}");
            assert_eq!(default_shell_start(Some("cmd")), Start::One { name, command });
        }
        assert_eq!(command_value(r#""C:\Program Files\Git\bin\bash.exe" --login -i"#),
            serde_json::json!([r"C:\Program Files\Git\bin\bash.exe", "--login", "-i"]));
        assert_eq!(command_value("powershell.exe"), serde_json::json!("powershell.exe"));
    }

    /// A quick action is found by where it stands, the folders' places first,
    /// and a path that walks into an action that is no folder, or off the end,
    /// finds nothing
    #[test]
    fn a_quick_action_is_found_by_where_it_stands() {
        let list: Vec<crate::config::ActionSpec> = serde_json::from_str(
            r#"[{"label":"a","body":"A"},
                {"label":"f","kind":"folder","items":[
                  {"label":"b","body":"B","lua":true},
                  {"label":"g","kind":"folder","items":[{"label":"c","body":"C"}]}]}]"#,
        )
        .unwrap();
        let at = |p: &[usize]| crate::config::action_at(&list, p).map(|a| a.label.as_str());
        assert_eq!(at(&[0]), Some("a"));
        assert_eq!(at(&[1]), Some("f"));
        assert!(crate::config::action_at(&list, &[1]).is_some_and(|f| f.is_folder()));
        assert_eq!(at(&[1, 0]), Some("b"));
        assert!(crate::config::action_at(&list, &[1, 0]).is_some_and(|a| a.lua && !a.is_folder()));
        assert_eq!(at(&[1, 1, 0]), Some("c"));
        assert_eq!(at(&[0, 0]), None, "an action was walked into as a folder");
        assert_eq!(at(&[2]), None);
        assert_eq!(at(&[]), None);
    }

    #[test]
    fn a_rename_keeps_archived_namesakes_and_follows_the_live_identity() {
        use super::{new_tab_uid, rename_tab_written_at, TabMark};
        let dir = std::env::temp_dir().join(format!("shikisha-tabname-{}", crate::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let (hidden, live, child) = (new_tab_uid(), new_tab_uid(), new_tab_uid());
        let doc = serde_json::json!({"desks":[{"name":"W","folders":[
            {"cwd":dir.join("archive"),"parked":true,"tabs":[{"name":"Same","uid":hidden,"command":"cmd"}]},
            {"cwd":dir.join("live"),"tabs":[{"name":"Same","uid":live,"command":"cmd",
                "children":[{"name":"Same","uid":child,"command":"cmd"}]}]}]}]});
        std::fs::write(&path, doc.to_string()).unwrap();
        let read = || {
            let cfg: Config = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            cfg.resolve_desks().0.remove(0)
        };
        let desk = read();
        let mark = TabMark::of(&desk, &desk.tabs[0]);
        rename_tab_written_at(&path, &desk.uid, 0, &mark, "Renamed").unwrap();
        let desk = read();
        let mark_child = TabMark::of(&desk, &desk.tabs[1]);
        rename_tab_written_at(&path, &desk.uid, 1, &mark_child, "").unwrap();
        let mut after: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(after["desks"][0]["folders"][0], doc["desks"][0]["folders"][0], "the archived namesake changed");
        let tab = &after["desks"][0]["folders"][1]["tabs"][0];
        assert_eq!(tab["uid"], live);
        assert_eq!(tab["name"], "Renamed");
        assert_eq!(tab["children"][0]["uid"], child);
        assert!(tab["children"][0].get("name").is_none());
        after["desks"][0]["folders"][1]["parked"] = true.into();
        std::fs::write(&path, after.to_string()).unwrap();
        let before = std::fs::read(&path).unwrap();
        assert!(rename_tab_written_at(&path, &desk.uid, 0, &mark, "Stale edit").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before, "a stale request renamed a newly archived tab");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A tab with no session -- a page, a panel -- is renamed by where it is
    /// written, and keeps the name automation settled on for it: written down
    /// beside the new name, so the row the board knows is the row that comes
    /// back. An empty name hands it back to its command
    #[test]
    fn a_page_is_renamed_where_it_is_written_and_keeps_its_id() {
        let dir = std::env::temp_dir().join(format!("shikisha-pagename-{}", crate::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        std::fs::write(&path, r#"{"desks":[{"name":"W","folders":[{"cwd":"D:/a","tabs":[
            {"name":"lead","command":"claude"},{"name":"Shop","command":"browser https://example.com"}]}]}]}"#).unwrap();
        let read = || {
            let cfg: Config = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            cfg.resolve_desks().0.remove(0)
        };
        let desk = read();
        let page = desk.tabs.iter().position(|t| t.cfg.name.as_deref() == Some("Shop")).unwrap();
        let mark = crate::config::TabMark::of(&desk, &desk.tabs[page]);
        assert_eq!(mark.id.as_deref(), Some("shop"), "the settled name is not what the board knows the page by");
        crate::config::rename_tab_written_at(&path, "W", page, &mark, " Store ").unwrap();
        let desk = read();
        let t = &desk.tabs[page];
        assert_eq!((t.cfg.name.as_deref(), t.cfg.id.as_deref()), (Some("Store"), Some("shop")), "the page came back as another row");
        assert_eq!(desk.tabs[0].cfg.name.as_deref(), Some("lead"), "the other tab was touched");
        // Under its new name it is still found, and an empty name unnames it
        let mark = crate::config::TabMark::of(&desk, t);
        crate::config::rename_tab_written_at(&path, "W", page, &mark, "").unwrap();
        let desk = read();
        assert_eq!((desk.tabs[page].cfg.name.as_deref(), desk.tabs[page].cfg.id.as_deref()), (None, Some("shop")));
        // A place that holds somebody else is refused rather than renamed
        let stranger = crate::config::TabMark { id: Some("nobody".into()), uid: None, name: None, argv: vec!["git".into()], folder: mark.folder.clone() };
        assert!(crate::config::rename_tab_written_at(&path, "W", page, &stranger, "x").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A host written from the add-a-project dialog is read back as one, signs
    /// in with its key, and a second of the same name is refused
    #[test]
    fn a_host_is_added_once_under_its_name_with_its_key() {
        let dir = std::env::temp_dir().join(format!("shikisha-hosts-{}", crate::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        std::fs::write(&path, r#"{"desks":[],"unknown_key":1}"#).unwrap();
        let spec = crate::config::HostSpec { name: " lab ".into(), at: "ssh://me@lab.example.com:2222".into(), key: Some("~/.ssh/lab".into()), ..Default::default() };
        crate::config::add_host_at(&path, &spec).unwrap();
        let cfg: crate::config::Config = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(cfg.hosts.len(), 1);
        assert_eq!((cfg.hosts[0].name.as_str(), cfg.hosts[0].key.as_deref()), ("lab", Some("~/.ssh/lab")));
        assert!(std::fs::read_to_string(&path).unwrap().contains("unknown_key"), "the rest of the settings went");
        let ssh = crate::config::host_spec(&cfg.hosts[0]).unwrap();
        assert_eq!((ssh.host.as_str(), ssh.port, ssh.user.as_str()), ("lab.example.com", 2222, "me"));
        assert!(ssh.key.as_deref().is_some_and(|k| !k.starts_with('~') && k.ends_with("lab")), "the key is not a path here: {:?}", ssh.key);
        assert!(crate::config::add_host_at(&path, &crate::config::HostSpec { name: "LAB".into(), ..spec.clone() }).is_err(), "a second lab was written");
        assert!(crate::config::add_host_at(&path, &crate::config::HostSpec { name: "x".into(), at: "lab.example.com".into(), ..Default::default() }).is_err(),
            "an address with no user was written");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What a server tab knows beyond its address is read back whole, and a
    /// tab that has none is not given an empty one
    #[test]
    fn a_server_tab_keeps_what_its_address_cannot_hold() {
        let cfg: Config = serde_json::from_str(
            r#"{"desks":[{"name":"W","id":"w","folders":[{"cwd":"D:/a","tabs":[
                 {"name":"prod","id":"prod","command":"ssh://rocky@example.com:22",
                  "server":{"key":"~/.ssh/id_ed25519","remote_dir":"/var/www",
                            "keepalive":30,"file_command":"sudo su -",
                            "jump":{"host":"gw.example.com","port":2222,"user":"jump"}}},
                 {"name":"plain","command":"ssh://a@b:22"}]}]}]}"#,
        )
        .unwrap();
        let desk = &cfg.desks[0];
        let tabs = &desk.folders[0].tabs;
        let sv = tabs[0].server.as_ref().expect("the connection settings were not read");
        assert_eq!(sv.key.as_deref(), Some("~/.ssh/id_ed25519"));
        assert_eq!(sv.remote_dir.as_deref(), Some("/var/www"));
        assert_eq!(sv.keepalive, Some(30));
        assert_eq!(sv.file_command.as_deref(), Some("sudo su -"));
        let j = sv.jump.as_ref().expect("the jump host was not read");
        assert_eq!((j.host.as_str(), j.port, j.user.as_str()), ("gw.example.com", Some(2222), "jump"));
        assert!(tabs[1].server.is_none(), "something not written has appeared");
    }

    /// A file panel carries its own address, written the way the world writes
    /// one, and is told apart from a terminal only by the scheme
    #[test]
    fn a_file_panel_is_an_address_like_any_other() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            sftp_endpoint(&v(&["sftp://deploy@example.com:2222"])),
            Some(("example.com".into(), 2222, "deploy".into()))
        );
        assert_eq!(
            sftp_endpoint(&v(&["SFTP://deploy@example.com"])),
            Some(("example.com".into(), 22, "deploy".into())),
            "upper case is the same thing. With no port written, 22"
        );
        // Half-written is still a panel: it has to hold its place and say what
        // it needs, not be handed to the launcher as the name of a program
        assert!(is_sftp_panel(&v(&["sftp://"])));
        assert_eq!(sftp_endpoint(&v(&["sftp://"])), None);
        // Somebody's own sftp command line is a command line
        assert!(!is_sftp_panel(&v(&["sftp", "deploy@example.com"])));
        assert!(!is_sftp_panel(&v(&["sftp"])));
        assert!(!is_sftp_panel(&[]));
        // The two schemes do not answer for each other
        assert_eq!(sftp_endpoint(&v(&["ssh://a@b:22"])), None);
        assert_eq!(ssh_endpoint(&v(&["sftp://a@b:22"])), None);
    }


    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    /// The settings screen and the app itself must classify "type = browser" by the same rule.
    ///
    /// If the check were split across two places, a tab could look like a browser
    /// on screen but launch a shell instead -- a mismatch
    #[test]
    fn a_browser_tab_is_told_apart_by_its_command() {
        assert_eq!(
            browser_url_of(&v(&["browser", "https://example.com/"])).as_deref(),
            Some("https://example.com/")
        );
        assert_eq!(
            browser_url_of(&v(&["web", "http://127.0.0.1:8080/"])).as_deref(),
            Some("http://127.0.0.1:8080/"),
            "the spelling web gets through too"
        );
        assert_eq!(
            browser_url_of(&v(&["BROWSER", "https://a.example/"])).as_deref(),
            Some("https://a.example/"),
            "case does not matter"
        );

        // Things that are not a browser
        assert!(browser_url_of(&v(&["cmd.exe"])).is_none());
        assert!(browser_url_of(&v(&["claude"])).is_none());
        assert!(browser_url_of(&v(&["browser"])).is_none(), "there is no URL");
        assert!(browser_url_of(&v(&["browser", "  "])).is_none(), "only spaces");
        assert!(browser_url_of(&[]).is_none());
        // Don't sweep in some other command that merely starts with "browser"
        assert!(browser_url_of(&v(&["browserify", "x"])).is_none());
    }

    /// A browser tab's appearance can be decided by config alone, with no Lua.
    ///
    /// Only what's written shows up; anything not written falls back to the default (hidden)
    #[test]
    fn a_browser_tab_can_be_dressed_from_the_settings_alone() {
        let t: super::TabConfig = serde_json::from_str(
            r#"{
                "name": "解析",
                "command": "browser https://example.com/",
                "nav": { "reload": true, "url": true },
                "ask": { "text": "読み終わったら押してください", "label": "解析する" }
            }"#,
        )
        .unwrap();
        let nav = t.nav.expect("the top bar was not read");
        assert!(nav.reload && nav.url, "what was written does not show");
        assert!(!nav.back && !nav.forward, "even what was not written shows");
        // The phone's pointing switch is one of this row's buttons and is
        // asked for the same way, so it is absent until somebody asks
        assert!(!nav.point, "the pointing switch shows without being asked for");
        let ask = t.ask.expect("the banner was not read");
        assert_eq!(ask.label, "解析する");

        // If nothing is written, neither is shown
        let bare: super::TabConfig =
            serde_json::from_str(r#"{"command": "browser https://example.com/"}"#).unwrap();
        assert!(bare.nav.is_none() && bare.ask.is_none());

        // The banner's mere presence means "show it" -- shown even with empty contents
        let empty: super::TabConfig =
            serde_json::from_str(r#"{"command": "browser https://x/", "ask": {}}"#).unwrap();
        assert!(empty.ask.is_some(), "an empty banner is treated as if there were none");
    }
}

#[cfg(test)]
mod machines_named_tests {
    /// A machine named anywhere in the settings -- under a folder, a project's
    /// checkout, a desk -- is found, so one whose entry was renamed away is
    /// never read as nobody's
    #[test]
    fn a_machine_named_anywhere_is_found() {
        let v = serde_json::json!({
            "desks": [{"folders": [{"cwd": "/home/user/a", "host": "gone", "sandbox": "m1"}],
                       "projects": [{"name": "p", "homes": [{"host": "vm", "sandbox": "m2"}]}]}],
            "folders": [{"sandbox": ""}],
        });
        let mut out = Vec::new();
        super::collect_sandboxes(&v, &mut out);
        out.sort();
        assert_eq!(out, vec!["m1".to_string(), "m2".to_string()]);
    }
}

#[cfg(test)]
mod append_on_host_tests {
    /// Two machines can each have a folder at the same path; a tab named for
    /// one of them goes into that one, and a tab named for none into the first
    #[test]
    fn a_tab_goes_into_the_folder_on_its_own_machine() {
        let path = std::env::temp_dir().join(format!("shikisha-append-{}.json", crate::random_hex(6)));
        let doc = serde_json::json!({"desks": [{"name": "D", "folders": [
            {"cwd": "/home/user/site", "host": "alpha", "tabs": []},
            {"cwd": "/home/user/site", "host": "beta", "tabs": []},
        ]}]});
        std::fs::write(&path, doc.to_string()).unwrap();
        let at = std::path::Path::new("/home/user/site");
        assert!(super::append_tab_at_on(&path, "D", serde_json::json!({"name": "t1", "command": "sh"}), Some(at), Some("beta")));
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let tabs = |i: usize| v["desks"][0]["folders"][i]["tabs"].as_array().map(|a| a.len()).unwrap_or(0);
        assert_eq!((tabs(0), tabs(1)), (0, 1), "the tab went to the other machine's folder");
        let _ = std::fs::remove_file(&path);
    }
}
