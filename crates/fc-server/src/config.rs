//! What the server reads from its command line and environment.
//!
//! Every flag has an environment variable, so a container can be configured without a command line. A flag wins over
//! its variable. The defaults fit a small team on one machine (collab-server.md §11).

use fc_sync::protocol::Capabilities;
use std::net::SocketAddr;
use std::path::PathBuf;

pub const HELP: &str = "\
fc-server: live collaboration server for Modde

Usage: fc-server [flags]

  --bind <ip:port>          where to listen (FC_SERVER_BIND)            default 127.0.0.1:0 (any free port)
  --data <folder>           where rooms and tokens live (FC_SERVER_DATA)  default ./fc-server-data
  --name <text>             the server's name in the app (FC_SERVER_NAME)  default \"Modde server\"
  --admin-token <secret>    needed to create a room (FC_SERVER_ADMIN_TOKEN)  default: made up and printed
  --public-url <url>        the address people outside use, e.g. a tunnel (FC_SERVER_PUBLIC_URL)
  --max-members <n>         members per room (FC_SERVER_MAX_MEMBERS)    default 10
  --max-rooms <n>           rooms on this server (FC_SERVER_MAX_ROOMS)  default 20
  --max-room-bytes <n>      bytes of files per room (FC_SERVER_MAX_ROOM_BYTES)  default 2 GB
  --max-asset-bytes <n>     bytes per file (FC_SERVER_MAX_ASSET_BYTES)  default 500 MB
  --exit-when-stdin-closes  stop when standard input ends (for an app that starts the server as its child)
  --help

Once it listens, the first line on standard output is one JSON object: {\"event\":\"listening\",\"url\":...}.";

#[derive(Clone, Debug)]
pub struct Config {
    pub bind: SocketAddr,
    pub data_dir: PathBuf,
    pub name: String,
    /// `None`: the server makes one up and prints it in its `listening` line.
    pub admin_token: Option<String>,
    pub public_url: Option<String>,
    pub capabilities: Capabilities,
    pub max_rooms: usize,
    pub exit_when_stdin_closes: bool,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            bind: SocketAddr::from(([127, 0, 0, 1], 0)),
            data_dir: PathBuf::from("fc-server-data"),
            name: "Modde server".to_owned(),
            admin_token: None,
            public_url: None,
            capabilities: Capabilities::self_hosted(),
            max_rooms: 20,
            exit_when_stdin_closes: false,
        }
    }
}

impl Config {
    /// Reads the flags (without the program name) and the environment. `Err` is the text to show the person.
    pub fn from_args(args: impl IntoIterator<Item = String>, env: impl Fn(&str) -> Option<String>) -> Result<Config, String> {
        let mut config = Config::default();
        let mut set = |key: &str, value: &str| config.set(key, value);
        for (key, variable) in FLAGS {
            if let Some(value) = env(variable).filter(|value| !value.is_empty()) {
                set(key, &value).map_err(|error| format!("{variable}: {error}"))?;
            }
        }
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let (key, inline) = match arg.split_once('=') {
                Some((key, value)) => (key.to_owned(), Some(value.to_owned())),
                None => (arg, None),
            };
            if key == "--exit-when-stdin-closes" {
                config.exit_when_stdin_closes = true;
                continue;
            }
            if !FLAGS.iter().any(|(flag, _)| *flag == key) {
                return Err(format!("unknown flag {key}\n\n{HELP}"));
            }
            let value = inline.or_else(|| args.next()).ok_or_else(|| format!("{key} needs a value"))?;
            config.set(&key, &value).map_err(|error| format!("{key}: {error}"))?;
        }
        Ok(config)
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let number = |text: &str| text.parse::<u64>().map_err(|_| format!("{text:?} is not a number"));
        match key {
            "--bind" => self.bind = value.parse().map_err(|_| format!("{value:?} is not ip:port"))?,
            "--data" => self.data_dir = PathBuf::from(value),
            "--name" => self.name = fc_sync::protocol::clean_name(value).ok_or("the name is empty")?,
            "--admin-token" => self.admin_token = Some(value.to_owned()),
            "--public-url" => self.public_url = Some(value.trim_end_matches('/').to_owned()),
            "--max-members" => self.capabilities.max_members = u32::try_from(number(value)?).map_err(|e| e.to_string())?,
            "--max-rooms" => self.max_rooms = usize::try_from(number(value)?).map_err(|e| e.to_string())?,
            "--max-room-bytes" => self.capabilities.max_room_bytes = number(value)?,
            "--max-asset-bytes" => self.capabilities.max_asset_bytes = number(value)?,
            other => return Err(format!("unknown flag {other}")),
        }
        Ok(())
    }
}

/// Each flag and the environment variable that sets the same thing.
const FLAGS: [(&str, &str); 9] = [
    ("--bind", "FC_SERVER_BIND"),
    ("--data", "FC_SERVER_DATA"),
    ("--name", "FC_SERVER_NAME"),
    ("--admin-token", "FC_SERVER_ADMIN_TOKEN"),
    ("--public-url", "FC_SERVER_PUBLIC_URL"),
    ("--max-members", "FC_SERVER_MAX_MEMBERS"),
    ("--max-rooms", "FC_SERVER_MAX_ROOMS"),
    ("--max-room-bytes", "FC_SERVER_MAX_ROOM_BYTES"),
    ("--max-asset-bytes", "FC_SERVER_MAX_ASSET_BYTES"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str], env: &[(&str, &str)]) -> Result<Config, String> {
        let env = |name: &str| env.iter().find(|(key, _)| *key == name).map(|(_, value)| (*value).to_owned());
        Config::from_args(args.iter().map(|arg| (*arg).to_owned()), env)
    }

    #[test]
    fn defaults_listen_on_a_free_local_port() {
        let config = parse(&[], &[]).unwrap();
        assert_eq!(config.bind.port(), 0);
        assert!(config.bind.ip().is_loopback());
        assert_eq!(config.capabilities.max_members, 10);
    }

    #[test]
    fn flags_beat_the_environment_and_both_are_checked() {
        let config = parse(&["--max-members", "3", "--name=Studio"], &[("FC_SERVER_MAX_MEMBERS", "7")]).unwrap();
        assert_eq!((config.capabilities.max_members, config.name.as_str()), (3, "Studio"));
        assert!(parse(&["--bind", "nope"], &[]).is_err());
        assert!(parse(&["--nope"], &[]).is_err());
        assert!(parse(&["--max-members"], &[]).is_err());
        assert!(parse(&[], &[("FC_SERVER_MAX_MEMBERS", "many")]).is_err());
    }
}
