import os,sys,subprocess,re,tempfile,itertools
T=os.environ.get('TCLSH','/tmp/steward-sets/bin/tclsh8.6')
M={'append':'append b x','set':'set b 1','dict':'dict set b a 1','foreach':'foreach b {1 2} {}','incr':'incr b','lappend':'lappend b 1','array':'array set b {x 1}','lassign':'lassign {1} b'}
F={'plain':'%s','catch':'catch {%s}','eval-list':'eval [list %s]','exp':'{*}[list %s]','catch-exp':'catch {{*}[list %s]}','catch-list':'catch [list %s]','catch-eval-list':'catch {eval [list %s]}','catch-up0-list':'catch {uplevel #0 [list %s]}','try':'try {%s} on error m {}','try-exp':'try {{*}[list %s]} on error m {}'}
for k in ('top','proc'):
  for f,g in F.items():
    row=[]
    for m,c in M.items():
      body=g%c+('\nputs [array size b]' if m=='array' else '')+'\nputs $b\n'
      s=body if k=='top' else 'proc p {} {\n'+body+'}\np\n'
      open('/tmp/steward-f1.tcl','w').write(s)
      r=subprocess.run([T,'/tmp/steward-f1.tcl'],capture_output=True,text=True);bad='can\'t read "b": no such' in r.stderr
      w=''.join('W' if re.search(r"W210.*'b'",subprocess.run(['tcl-'+b,'diag','/tmp/steward-f1.tcl'],capture_output=True,text=True).stdout) else '.' for b in sys.argv[1].split(','))
      if 'W' in w or bad:row.append(f'{m}:{w}{" FAILS" if bad else ""}')
    print(k,f,row)
