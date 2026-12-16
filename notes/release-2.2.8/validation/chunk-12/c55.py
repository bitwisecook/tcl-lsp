import json,os,subprocess,resource,sys
from pathlib import Path
T=Path("/home/user/rc/target/debug"); N=Path("/home/user/audit/notes/2127/chunk-12")
ENV=dict(os.environ,LANG="C.UTF-8",LC_ALL="C.UTF-8");ENV.pop("TCL_LIBRARY",None)
def lim():
    resource.setrlimit(resource.RLIMIT_AS,(2<<30,2<<30));resource.setrlimit(resource.RLIMIT_CORE,(0,0))
def run(a):
    p=subprocess.run(a,capture_output=True,env=ENV,timeout=120,preexec_fn=lim)
    return dict(status=p.returncode,stdout=p.stdout.decode("utf-8","backslashreplace")[:600],stderr=p.stderr.decode("utf-8","backslashreplace")[:300])
cases=[N/"compiled-repeat.tcl"]+sorted(Path("/tmp/claude-0/s/252694261972/scratchpad/validate-12").glob("ctl-3*.tcl"))
for rel,pin in [("8.4","8.4.20"),("8.5","8.5.19"),("8.6","8.6.18"),("9.0","9.0.5"),("9.1","9.1.0")]:
    sh=os.path.expanduser(f"~/.local/bin/tclsh{rel}")
    for s in cases:
        e=run([sh,s])
        for en,b in (("tclvm",T/"tclvm"),("standalone",T/"examples/run_script")):
            a=run([b,"--tcl-version",rel,s])
            print(json.dumps(dict(pin=pin,case=s.name,engine=en,match=a==e,e=e,a=a)))
