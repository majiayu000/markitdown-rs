//! `markitdown` command line, compatible with the Python CLI.

mod mcp;
mod mcp_http;

use markitdown_core::fetch;
use markitdown_core::{Options, StreamInfo};
use std::io::{Read, Write};
use std::process::ExitCode;

const USAGE: &str =
    "usage: markitdown [-h] [-v] [-o OUTPUT] [-x EXTENSION] [-m MIME_TYPE] [-c CHARSET]
                  [--keep-data-uris] [filename]

Convert various file formats to markdown.

`markitdown mcp` runs an MCP server on stdio instead (tool: convert_to_markdown);
`markitdown mcp --http [--host HOST] [--port PORT]` serves it over HTTP.

FILENAME can be a path, an http(s):// URL, a file: URI or a data: URI.
If FILENAME is empty, markitdown reads from stdin.

options:
  -h, --help            show this help message and exit
  -v, --version         show the version number and exit
  -o, --output OUTPUT   Output file name. If not provided, output is written to stdout.
  -x, --extension EXTENSION
                        Provide a hint about the file extension (e.g., when reading from stdin).
  -m, --mime-type MIME_TYPE
                        Provide a hint about the file's MIME type.
  -c, --charset CHARSET
                        Provide a hint about the file's charset (e.g., UTF-8).
  --keep-data-uris      Keep data URIs (like base64-encoded images) in the output.

Supported formats: see https://github.com/majiayu000/markitdown-rs#compatibility";

struct Args {
    filename: Option<String>,
    output: Option<String>,
    extension: Option<String>,
    mime_type: Option<String>,
    charset: Option<String>,
    keep_data_uris: bool,
}

fn check_switch(arg: &str) -> Result<(), String> {
    if let Some((flag, _)) = arg.split_once('=') {
        return Err(format!("argument {flag}: does not take a value"));
    }
    Ok(())
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        filename: None,
        output: None,
        extension: None,
        mime_type: None,
        charset: None,
        keep_data_uris: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        if a == "--" {
            // Everything after the option terminator is a literal operand.
            for filename in it {
                if args.filename.is_some() {
                    return Err(format!("unrecognized arguments: {filename}"));
                }
                args.filename = Some(filename);
            }
            break;
        }
        let (flag, inline) = if a.starts_with("--") {
            a.split_once('=')
                .map_or((a.as_str(), None), |(f, v)| (f, Some(v)))
        } else if matches!(a.as_bytes(), [b'-', b'o' | b'x' | b'm' | b'c', _, ..]) {
            // argparse accepts both -xcsv and -x=csv for value-taking flags.
            let (flag, value) = a.split_at(2);
            (flag, Some(value.strip_prefix('=').unwrap_or(value)))
        } else {
            (a.as_str(), None)
        };
        let mut value = |name: &str| {
            inline
                .map(str::to_owned)
                .or_else(|| it.next())
                .ok_or_else(|| format!("argument {name}: expected one argument"))
        };
        match flag {
            "-h" | "--help" => {
                check_switch(&a)?;
                println!("{USAGE}");
                std::process::exit(0);
            }
            "-v" | "--version" => {
                check_switch(&a)?;
                println!(
                    "markitdown {} (markitdown-rs, compatible with markitdown 0.1.9)",
                    env!("CARGO_PKG_VERSION")
                );
                std::process::exit(0);
            }
            "-o" | "--output" => args.output = Some(value("-o/--output")?),
            "-x" | "--extension" => args.extension = Some(value("-x/--extension")?),
            "-m" | "--mime-type" => args.mime_type = Some(value("-m/--mime-type")?),
            "-c" | "--charset" => args.charset = Some(value("-c/--charset")?),
            "--keep-data-uris" => {
                check_switch(&a)?;
                args.keep_data_uris = true;
            }
            "-d"
            | "--use-docintel"
            | "--use-cu"
            | "--use-content-understanding"
            | "-p"
            | "--use-plugins"
            | "--list-plugins"
            | "-e"
            | "--endpoint"
            | "--cu-endpoint"
            | "--cu-analyzer"
            | "--cu-file-types" => {
                return Err(format!("{flag} is not supported by markitdown-rs"));
            }
            f if f.starts_with('-') && f != "-" => {
                return Err(format!("unrecognized arguments: {f}"));
            }
            _ if args.filename.is_none() => args.filename = Some(a),
            _ => return Err(format!("unrecognized arguments: {a}")),
        }
    }
    Ok(args)
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    // the source's own stream info (path, URL response or data URI), then
    // the -x/-m/-c hints on top
    let (data, mut info) = match &args.filename {
        Some(f) => fetch::load(f).map_err(|e| e.to_string())?,
        None => {
            let mut buf = Vec::new();
            std::io::stdin()
                .read_to_end(&mut buf)
                .map_err(|e| e.to_string())?;
            (buf, StreamInfo::default())
        }
    };
    if let Some(x) = args
        .extension
        .as_deref()
        .map(|x| x.trim().to_lowercase())
        .filter(|x| !x.is_empty())
    {
        info.extension = Some(if x.starts_with('.') {
            x
        } else {
            format!(".{x}")
        });
    }
    if let Some(m) = args
        .mime_type
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty())
    {
        if m.matches('/').count() != 1 {
            return Err(format!("Invalid MIME type: {m}"));
        }
        info.mimetype = Some(m.to_string());
    }
    if let Some(c) = args
        .charset
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty())
    {
        info.charset = Some(c.to_string());
    }
    let opts = Options {
        keep_data_uris: args.keep_data_uris,
        youtube_transcript: Some(fetch::transcript_hook()),
        ..Default::default()
    };
    let md = markitdown_core::convert(&data, &info, &opts).map_err(|e| e.to_string())?;
    match &args.output {
        Some(path) => std::fs::write(path, md).map_err(|e| format!("{path}: {e}"))?,
        None => {
            let mut out = std::io::stdout().lock();
            out.write_all(md.as_bytes())
                .and_then(|_| out.write_all(b"\n"))
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    // `markitdown mcp`, unless a file of that name is meant
    let mut args = std::env::args().skip(1);
    let result = if args.next().as_deref() == Some("mcp") && !std::path::Path::new("mcp").exists() {
        mcp::main(args)
    } else {
        run()
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("markitdown: {e}");
            ExitCode::FAILURE
        }
    }
}
