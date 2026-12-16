import json,os,subprocess,sys
from pathlib import Path
from tempfile import NamedTemporaryFile
A=Path("/home/user/audit/notes"); RC=Path("/home/user/rc"); T=RC/"target/debug"
ENV=dict(os.environ,LANG="C.UTF-8",LC_ALL="C.UTF-8"); ENV.pop("TCL_LIBRARY",None)
H=Path("/tmp/claude-0/s/252694261972/scratchpad/validate-12")
def run(a,src=None):
    p=subprocess.run(a,input=src,capture_output=True,env=ENV,timeout=60)
    return dict(status=p.returncode,stdout=p.stdout.decode("utf-8","backslashreplace"),stderr=p.stderr.decode("utf-8","backslashreplace"))
cases=sorted((A/"release-2.2.8/engine-reference/2177").glob("*.tcl"))+[RC/"rust/tcl-vm/tests/data/tclsh_parity/character_command_offsets.tcl",A/"2177/chunk-12/c63-captures.tcl"]+sorted(H.glob("ctl-*.tcl"))
opt=A/"2177/chunk-12/optimiser-offset.tcl"
eng={"tclvm":T/"tclvm","standalone":T/"examples/run_script"}
pins=[("8.4","8.4.20"),("8.5","8.5.19"),("8.6","8.6.18"),("9.0","9.0.5"),("9.1","9.1.0")]
bad=0;n=0
for rel,pin in pins:
    sh=os.path.expanduser(f"~/.local/bin/tclsh{rel}")
    assert run([sh],b"puts [info patchlevel]\n")["stdout"]==pin+"\n"
    for s in cases:
        e=run([sh,s])
        for en,b in eng.items():
            a=run([b,"--tcl-version",rel,s]); m=a==e
            if s.name=="case.tcl" and rel.startswith("9."):
                msg='invalid command name "case"'
                m=a["status"]==e["status"]==1 and a["stdout"]==e["stdout"]=="" and msg in e["stderr"] and msg in a["stderr"]
            n+=1;bad+=not m
            print(json.dumps(dict(pin=pin,case=s.name,engine=en,match=m,expected=e,actual=a),ensure_ascii=False))
    e=run([sh,opt])
    for d in ("tcl",f"tcl{rel}"):
        r=run([T/"tcl","opt","--dialect",d,opt])
        with NamedTemporaryFile("w",encoding="utf-8",suffix=".tcl") as f:
            f.write(r["stdout"]);f.flush();a=run([sh,f.name])
        m=r["status"]==0 and not r["stderr"] and a==e and "-start 2147483648" in r["stdout"] and "puts aXc" in r["stdout"]
        n+=1;bad+=not m
        print(json.dumps(dict(pin=pin,case="optimiser:"+d,engine="opt",match=m,expected=e,actual=a),ensure_ascii=False))
print("TOTAL",n,"MISMATCH",bad,file=sys.stderr)
