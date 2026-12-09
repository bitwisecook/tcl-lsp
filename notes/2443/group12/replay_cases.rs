// Replay of #2443 / #2444 against one engine: the issues' exact bodies plus
// below-cap controls. Prints one row per case and fails on any mismatch.
use std::rc::Rc;
use std::time::Duration;

use tcl_engine_api::{
    Budget, BudgetKind, CompileUnit, Engine, EngineError, HostCommand, HostOutcome, Value,
};

struct Exhausted;

impl HostCommand for Exhausted {
    fn invoke(&self, _arguments: &[Value]) -> Result<HostOutcome, EngineError> {
        Err(EngineError::BudgetExceeded(BudgetKind::Commands))
    }
}

fn run<E: Engine>(engine: &mut E, body: &str) -> Result<String, EngineError> {
    let unit = CompileUnit {
        name: "replay",
        parameters: &["words", "ctx"],
        body,
    };
    let handle = engine.compile(unit)?;
    engine
        .invoke(&handle, &[Value::list([]), Value::dict_of::<&str>([])])
        .map(|value| value.as_str().unwrap_or("<non-string>").to_owned())
}

fn ok(text: &str) -> Result<String, EngineError> {
    Ok(text.to_owned())
}

const NINE: &str = "abcdefgh abcdefgh abcdefgh abcdefgh abcdefgh abcdefgh abcdefgh abcdefgh abcdefgh";
const EIGHT: &str = "abcdefgh abcdefgh abcdefgh abcdefgh abcdefgh abcdefgh abcdefgh abcdefgh";

pub fn replay<E: Engine>(label: &str, new: impl Fn() -> E) {
    let commands = Err(EngineError::BudgetExceeded(BudgetKind::Commands));
    let value_size = Err(EngineError::BudgetExceeded(BudgetKind::ValueSize));
    let cases: Vec<(&str, String, Result<String, EngineError>)> = vec![
        ("#2443 host", "catch {exhausted}; return exact".into(), commands.clone()),
        ("#2443 value", "catch {string repeat abcdefgh 100}; return exact".into(), value_size.clone()),
        ("#2443 control", "catch {string repeat abcdefgh 8}; return exact".into(), ok("exact")),
        ("#2443 control", "catch {error boom}; return exact".into(), ok("exact")),
        ("#2444 cat", format!("return [string cat {NINE}]"), value_size.clone()),
        ("#2444 lrepeat", "return [lrepeat 100 abcdefgh]".into(), value_size.clone()),
        ("#2444 control", format!("string length [string cat {EIGHT}]"), ok("64")),
        ("#2444 control", "string length [lrepeat 7 abcdefgh]".into(), ok("62")),
        ("#2444 control", "return [string cat ab cd]".into(), ok("abcd")),
    ];
    let mut failed = Vec::new();
    for (tag, body, want) in &cases {
        let mut engine = new();
        engine
            .set_budget(
                Budget::of_commands(1_000)
                    .with_wall_clock(Duration::from_secs(5))
                    .with_max_value_bytes(64),
            )
            .expect("the engine enforces the budget");
        engine
            .define_command("exhausted", Rc::new(Exhausted))
            .expect("registers");
        let got = run(&mut engine, body);
        let verdict = if &got == want { "ok" } else { "MISMATCH" };
        println!("{label}\t{tag}\t{body}\t{got:?}\t{verdict}");
        if &got != want {
            failed.push(body.clone());
        }
    }
    // A fresh invocation on the same engine after a caught breach starts clean.
    let mut engine = new();
    engine
        .set_budget(Budget::of_commands(1_000).with_max_value_bytes(64))
        .expect("budget");
    engine
        .define_command("exhausted", Rc::new(Exhausted))
        .expect("registers");
    let first = run(&mut engine, "catch {exhausted}; return exact");
    let second = run(&mut engine, "return exact");
    println!("{label}\t#2443 next\tcatch {{exhausted}}; return exact → return exact\t{first:?} → {second:?}");
    if first != commands || second != ok("exact") {
        failed.push("next invocation".into());
    }
    assert!(failed.is_empty(), "{label}: {failed:?}");
}
