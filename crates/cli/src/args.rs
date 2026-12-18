//! The owner interface and the bounded host subset share the same client.
use clap::{Args, Parser, Subcommand, ValueEnum};
use clumsies_bridge::hosts::Host;
use clumsies_memory::Id;
use std::path::PathBuf;

#[derive(Parser)]
#[command(version, about = "Personal memory for your agents")]
pub struct Cli {
    /// Print compact JSON. Errors go to stderr.
    #[arg(long, global = true)]
    pub json: bool,
    #[command(subcommand)]
    pub command: Action,
}

#[derive(Subcommand)]
pub enum Action {
    /// Show the signed-in account, library and sync status. Starts the local service if needed.
    Status,
    /// Sign in or create a personal library with a verified identity.
    Login {
        #[command(flatten)]
        options: SignIn,
    },
    /// Sign out on this device. If remote_revoked is false, the server did not confirm sign-out.
    Logout,
    /// Merge a JSON object on stdin into the current device settings.
    Configure,
    /// Allow an agent to record conversations and look up memories on this device.
    Connect { host: Integration },
    /// Remove the agent’s Clumsies hooks and revoke its access to this library.
    Disconnect { host: Integration },
    /// Sync this library with the personal server using the device’s privacy settings.
    Sync,
    /// Rebuild the search index without changing memories or original messages.
    Rebuild,
    /// Browse the library or search by keyword.
    List {
        /// Choose memories, facts, instructions, about_me, pending, explicit,
        /// inferred, experiences, revoked, search, activity or portrait.
        #[arg(default_value = "memories")]
        collection: String,
        #[arg(long, default_value = "")]
        search: String,
        #[arg(long, default_value_t = 0)]
        offset: u32,
        #[arg(long, default_value_t = 30)]
        limit: u32,
    },
    /// Look up nodes by name or alias. Distinct objects may share a name.
    Nodes {
        #[arg(default_value = "")]
        text: String,
        #[arg(long, default_value_t = 0)]
        offset: u32,
    },
    /// List statements attached to a node, including their current versions.
    Node {
        id: Id,
        #[arg(long, default_value_t = 0)]
        offset: u32,
    },
    /// Split, merge, rename or restore a node. Read the edit and statement versions as JSON on stdin.
    Identity,
    /// Inspect a memory or experience with related records.
    Detail {
        id: Id,
        #[arg(long, default_value_t = 0)]
        offset: u32,
    },
    /// Read original messages. Use the returned --version and next offset for subsequent pages.
    Source {
        event: Id,
        #[arg(long)]
        version: Option<Id>,
        #[arg(long, default_value_t = 0)]
        offset: u32,
    },
    /// Correct a memory. Supply the complete replacement Meaning as JSON on stdin.
    Correct(Revision),
    /// Stop suggesting this memory without deleting it.
    Revoke(Revision),
    /// Reinstate a previously revoked memory.
    Resume(Revision),
    /// Protect a memory or experience from automatic deletion. Use --off to remove protection.
    Protect {
        #[command(flatten)]
        record: Revision,
        #[arg(long)]
        off: bool,
    },
    /// Permanently delete the record and update dependent memories. A newer edit cancels deletion.
    Delete(Revision),
    /// Remove an experience's original fragments and retain the summary.
    Release(Revision),
    /// Test whether this record can be found within the time limit. This check never deletes content.
    Assess {
        #[command(flatten)]
        record: Revision,
        #[arg(long)]
        cue: Option<String>,
    },
    /// Import an explicitly selected Codex, Claude Code or Clumsies JSONL transcript.
    Import { file: PathBuf },
    /// Observe one upstream event. Read its visible text on stdin.
    Observe {
        #[command(flatten)]
        event: Event,
        #[arg(long)]
        actor: String,
    },
    /// Observe a user prompt from stdin and recall relevant memories.
    Prompt(Event),
    /// Recall for a query on stdin without creating a new observation.
    Recall {
        #[command(flatten)]
        event: Event,
        #[arg(long)]
        historical: bool,
        /// When the fact applied, in Unix milliseconds.
        #[arg(long)]
        as_of: Option<i64>,
        /// What was recorded by this time, in Unix milliseconds.
        #[arg(long)]
        known_at: Option<i64>,
        #[arg(long)]
        quote: bool,
        #[arg(long)]
        target: Option<Id>,
    },
    /// Report actual use as a JSON array of offered references on stdin.
    Adopt {
        #[arg(long)]
        host: String,
        #[arg(long)]
        session: String,
        #[arg(long)]
        recall: Id,
    },
    /// Submit a conditional, evidence-linked inference as Proposal JSON on stdin.
    Learn {
        #[arg(long)]
        host: String,
    },
    /// Run the stdio MCP server, scoped to this host and account.
    Mcp {
        #[arg(long)]
        host: String,
    },
    /// Process a host hook on stdin without blocking the agent on library errors.
    Hook {
        #[arg(long)]
        host: Integration,
        #[arg(long)]
        managed: Option<Id>,
    },
    /// Stop the resident process. A later client can start it again.
    Stop,
}

#[derive(Args)]
pub struct SignIn {
    /// Send a six-digit sign-in code to this email address.
    #[arg(
        long,
        required_unless_present = "provider",
        conflicts_with = "provider"
    )]
    pub email: Option<String>,
    /// Authorize Google or GitHub in the browser on this computer.
    #[arg(long,value_parser=["google","github"])]
    pub provider: Option<String>,
    /// Read the one-time code from stdin instead of the terminal prompt.
    #[arg(long, requires = "email")]
    pub code_stdin: bool,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Integration {
    Codex,
    Claude,
}
impl From<Integration> for Host {
    fn from(value: Integration) -> Self {
        match value {
            Integration::Codex => Host::Codex,
            Integration::Claude => Host::Claude,
        }
    }
}

#[derive(Args)]
pub struct Revision {
    pub id: Id,
    /// Use the version returned by list or detail to avoid overwriting a newer edit.
    pub version: Id,
}

#[derive(Args)]
pub struct Event {
    /// Project where the conversation takes place. The prompt can discuss another.
    #[arg(long)]
    pub project: Option<String>,
    #[arg(long)]
    pub host: String,
    #[arg(long)]
    pub session: String,
    /// Stable upstream event ID. Use the same value on retries.
    #[arg(long)]
    pub event: String,
    #[arg(long)]
    pub response_to: Option<Id>,
    #[arg(long)]
    pub goal: Option<Id>,
}
