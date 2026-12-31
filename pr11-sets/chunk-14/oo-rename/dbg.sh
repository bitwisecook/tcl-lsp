# usage: dbg.sh  (cases in /tmp/oo/cases.txt: python tuples "(prog,new)")
cd /home/user/w3409/rust
python3 - <<'P'
import re
p='tcl-lsp-core/tests/ordinary_rename_check.rs'; s=open(p).read()
i=s.index('#[test]\nfn debug()') if 'fn debug()' in s else len(s)
c=eval('['+open('/tmp/oo/cases.txt').read()+']')
q=lambda x:'"'+x.replace('\\','\\\\').replace('"','\\"').replace('\n','\\n')+'"'
open(p,'w').write(s[:i]+'#[test]\nfn debug() {\n    for (p, n) in [\n'+''.join(f'        ({q(a)}, {q(b)}),\n' for a,b in c)+'    ] {\n        eprintln!("{p}=> {:?}\\n", renamed(p, n));\n    }\n}\n')
P
cd ..; source scripts/dev/agent-build-env.sh >/dev/null; unset CARGO_TARGET_DIR; CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_OPT_LEVEL=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_OPT_LEVEL=1 CARGO_PROFILE_TEST_DEBUG=0 timeout 580 cargo test -p tcl-lsp-core --test ordinary_rename_check debug -- --nocapture 2>&1 | grep -v "Compiling\|^warning" | grep -E "^error|=>|panicked|DBG" -A${A:-6}
