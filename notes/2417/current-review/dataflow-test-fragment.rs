#[test]
fn dataflow_keeps_a_proc_named_top_separate_from_the_script() {
    for name in ["top", "top2"] {
        let source = format!(
            "set g 1\nproc {name} {{x}} {{exec $x}}\nset input [gets stdin]\n{name} $input\n"
        );
        let output = run_tcl(&["dataflow", "--source", &source, "--dialect", "tcl8.6", "--json"]);
        let graph: serde_json::Value = serde_json::from_str(&output).expect("dataflow JSON");
        assert!(
            graph["taint_warnings"].as_array().unwrap().iter().any(|warning| {
                warning["code"] == "T100" && warning["line"] == 1 && warning["variable"] == "x"
            }),
            "{graph}"
        );
        assert!(
            graph["tainted_variables"].as_array().unwrap().iter().any(|variable| {
                variable["scope"] == "<top-level>" && variable["variable"] == "input"
            }),
            "{graph}"
        );
    }
}
