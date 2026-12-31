import subprocess,json,sys
def run(b,cases):
  p=subprocess.Popen([b],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True)
  def rq(i,m,q):
    p.stdin.write(json.dumps(dict(jsonrpc='2.0',id=i,method=m,params=q))+'\n'); p.stdin.flush()
    return json.loads(p.stdout.readline())
  rq(1,'initialize',dict(protocolVersion='2024-11-05',capabilities={},clientInfo=dict(name='t',version='1')))
  p.stdin.write('{"jsonrpc":"2.0","method":"notifications/initialized"}\n'); p.stdin.flush()
  for src in cases:
    seen={}
    for l in range(3):
      for c in range(30):
        t=rq(9,'tools/call',dict(name='brace_expr',arguments=dict(source=src,line=l,character=c,dialect='tcl8.6')))['result']['content'][0]['text']
        seen.setdefault(t,[]).append((l,c))
    for t,w in seen.items(): print(repr(src),'->',t if t=='null' else repr(json.loads(t)['rewritten']),w[0],w[-1])
  p.kill()
run(sys.argv[1],['expr $x + 1\n','expr "abs(-2)" + 1\n','expr "1 + 1" * $x\n','expr \\$x*2\n','expr "$x > 3"\n','puts [expr $x + 1]\n','set y [expr $x + 1]\n','proc f {x} {\n  return [expr $x + 1]\n}\n','proc f {x} {\n  expr $x + 1\n}\n','expr [string length [string trim " a "]] + 1\n'])
