//! sigmaos-secure-boot — Secure Boot state via efivarfs.

use sigmaos_secure_boot::sb;
use std::path::PathBuf;
use std::process::exit;

fn opt_value(args: &[String], flag: &str, default: &str) -> String {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].clone())
        .unwrap_or_else(|| default.to_string())
}

fn usage() -> ! {
    eprintln!("usage: sigmaos-secure-boot <command> [--dir PATH]");
    eprintln!("commands:");
    eprintln!("  status              Secure Boot / SetupMode / key db state");
    eprintln!("  get <var>           raw value of an NVRAM variable");
    eprintln!("  plan <step>...      run a validated step plan");
    exit(2);
}

fn decode(v: &efivar::EfiVariable) -> String {
    if let Some(s) = v.as_utf16() {
        if !s.is_empty() && !s.contains('\0') {
            return format!("utf16: {s:?}");
        }
    }
    if let Some(s) = v.as_utf8() {
        if !s.is_empty() && s.chars().all(|c| !c.is_control()) {
            return format!("utf8: {s:?}");
        }
    }
    if v.data.len() == 1 {
        format!("u8: {}", v.data[0])
    } else if v.data.len() == 2 {
        format!("u16: {}", u16::from_le_bytes([v.data[0], v.data[1]]))
    } else if v.data.len() == 4 {
        format!(
            "u32: {}",
            u32::from_le_bytes([v.data[0], v.data[1], v.data[2], v.data[3]])
        )
    } else {
        let hex: String = v.data.iter().take(48).map(|b| format!("{b:02x}")).collect();
        format!("hex: {hex}… ({} bytes)", v.data.len())
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        usage();
    }
    let dir = PathBuf::from(opt_value(&args, "--dir", efivar::efivars::DEFAULT_DIR));
    let result: Result<(), String> = (|| {
        match args[0].as_str() {
            "status" => {
                let state = sb::read_state(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                for line in sb::status_lines(&state) {
                    println!("{line}");
                }
            }
            "get" => {
                let name = args.get(1).ok_or("usage: get <var>")?;
                let vars = sb::get_var(&dir, name).map_err(|e| e.to_string())?;
                match vars.first() {
                    Some(v) => {
                        println!("{}-{} attrs=0x{:08x}", v.name, v.guid, v.attributes);
                        println!("{}", decode(v));
                    }
                    None => return Err(format!("{name}: not found")),
                }
            }
            "plan" => {
                let mut plan = sigmaos_secure_boot::Plan::new();
                for step in &args[1..] {
                    plan.add_step(step.clone()).map_err(|e| e.to_string())?;
                }
                let done = plan
                    .run(|step| {
                        println!("[plan] {step}");
                        Ok(())
                    })
                    .map_err(|e| e.to_string())?;
                println!("completed {} step(s)", done.len());
            }
            other => return Err(format!("unknown command: {other}")),
        }
        Ok(())
    })();
    match result {
        Ok(()) => {}
        Err(e) => {
            eprintln!("sigmaos-secure-boot: {e}");
            if e.starts_with("unknown command") {
                usage();
            }
            exit(1);
        }
    }
}
