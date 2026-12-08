import json, os, pathlib, subprocess
p=pathlib.Path('/tmp/c82-prefer-review'); env=os.environ.copy()
env.pop('TCL_LIBRARY',None); env.pop('TCL_PKG_PREFER_LATEST',None)
for version in ['8.5','8.6','9.0','9.1']:
 for kind,cmd in [('reference',[f'/tmp/tcl-since-225/2189/review/ref-bin-9.0.5/tclsh{version}',str(p/'probe.tcl')]),('vm',[str(p/'tclvm'),'--tcl-version',version,str(p/'probe.tcl')])]:
  r=subprocess.run(cmd,env=env,cwd='/tmp',capture_output=True)
  print(json.dumps(dict(version=version,kind=kind,command=cmd,cwd='/tmp',TCL_LIBRARY='unset',TCL_PKG_PREFER_LATEST='unset',exit=r.returncode,stdout=r.stdout.decode(),stderr=r.stderr.decode())))
