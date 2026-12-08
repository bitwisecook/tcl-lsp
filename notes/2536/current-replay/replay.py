import hashlib, json, os, pathlib, subprocess
root=pathlib.Path('/tmp/2536-current-product')
env=os.environ.copy(); env.pop('TCL_LIBRARY',None)
for fixture in ('startup','caught','refusal'):
 path=str(root/(fixture+'.tcl'))
 for kind,cmd in [('reference',['/tmp/tcl-since-225/2189/review/ref-bin-9.0.5/tclsh8.4',path]),('vm',[str(root/'tclvm'),'--tcl-version','8.4',path])]:
  p=subprocess.run(cmd,env=env,cwd='/tmp',capture_output=True)
  for name,data in [('stdout',p.stdout),('stderr',p.stderr)]: (root/(fixture+'.'+kind+'.'+name)).write_bytes(data)
  row={'fixture':fixture,'kind':kind,'command':cmd,'cwd':'/tmp','TCL_LIBRARY':'unset for both; reference wrapper also unsets','exit':p.returncode,'stdout':p.stdout.decode(),'stderr':p.stderr.decode()}
  print(json.dumps(row))
