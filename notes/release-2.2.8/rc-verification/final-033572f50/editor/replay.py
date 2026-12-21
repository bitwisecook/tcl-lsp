import csv, hashlib, importlib.util, json, os, re, shutil, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
root=Path('/workspace/steward-final-rc')
audit=Path('/workspace/steward-audit/notes')
rc=audit/'release-2.2.8'
saved=rc/'rc-verification'
inputs=Path(__file__).resolve().parent
out=inputs
probe=root/'.claude/skills/tcl-probe/tcl_probe.py'
binary=root/'target/release/tcl'
server=root/'target/release/tcl-lsp-server'
os.environ['PYTHONDONTWRITEBYTECODE']='1'
sys.dont_write_bytecode=True
for name,sub in [('XDG_CONFIG_HOME','config'),('XDG_CACHE_HOME','cache'),('XDG_STATE_HOME','state')]:
 os.environ[name]=str(out/'profile'/sub)
os.environ['TCL_PROBE_TCLSH_DIR']='/workspace/steward-rust/.reference-bin'
spec=importlib.util.spec_from_file_location('tcl_probe',probe)
h=importlib.util.module_from_spec(spec)
sys.modules[spec.name]=h
spec.loader.exec_module(h)
def read(name): return json.loads((saved/f'{name}.json').read_text())
def cmd(args):
 p=subprocess.run([sys.executable,probe,*args,'--require-fresh','--json'],cwd=root,text=True,capture_output=True,timeout=120)
 if p.returncode not in (0,1) or not p.stdout: raise RuntimeError((p.returncode,p.stderr))
 return json.loads(p.stdout)
def scope(group,i,file):
 folder=out/group/str(i)
 folder.mkdir(parents=True,exist_ok=True)
 return Path(shutil.copyfile(file,folder/file.name))
def signature(rows,base):
 rows=[r for r in rows if not r.get('suppressed')]
 return [(r[f'line{base}'],r[f'col{base}'],r['code']) for r in rows if r[f'line{base}'] is not None]
def expect_diags(value):
 return sorted((int(l),int(c),k) for k,l,c in re.findall(r'(\w+)@(\d+):(\d+)',value))
def completion(i,row):
 c=row['case']
 profile=row['profile']
 plan=positions[c,profile]
 source=next((rc/'2733/repros').glob(c+'.*'))
 file=scope('completion',i,source)
 line,col=map(int,plan.split(':'))
 result=cmd(['diag',str(file),'--tcl-bin',str(binary),'--dialect',profile,'--show-suppressed'])
 with h.LspSession(file.parent,server) as s:
  uri=s.open(file,profile)
  diag=h.op_diagnostics(s,uri,settle=True)
  comp=h.op_completion(s,uri,dict(line0=line,col0=col))
 expected=row['expected']
 names={'scan','seconds','length','HTTP::header'}
 actual=sorted((x['label'], x['detail'] or 'built-in') for x in comp['items'] if x['label'] in names)
 want=sorted(re.findall(r'(\S+) \((.*?)\)(?=, \S+ \(|$)',expected[0]))
 cli=sorted(signature(result['diagnostics'],1))
 lsp=sorted(signature(diag['diagnostics'],0))
 return dict(expected=expected,actual=[actual,cli,lsp],matches=actual==want and cli==expect_diags(expected[1]) and lsp==expect_diags(expected[2]),completion=comp)
positions={}
with (rc/'2733/merged.tsv').open() as f:
 for row in csv.reader(f,delimiter='\t'):
  positions[tuple(row[:2])]=row[2]
def matrix(group,rows,worker):
 def one(item):
  i,row=item
  try: return dict(row=i,case=row.get('case',row.get('fixture')),profile=row.get('profile'),**worker(i,row))
  except Exception as e: return dict(row=i,case=row.get('case',row.get('fixture')),profile=row.get('profile'),unrun=str(e))
 with ThreadPoolExecutor(max_workers=4) as pool: result=list(pool.map(one,enumerate(rows)))
 write(group,result)
all_results={}
def write(group,result):
 all_results[group]=result
 (out/f'{group}-results.json').write_text(json.dumps(result,ensure_ascii=False,indent=2)+'\n')
 print(group,'pass',sum(r.get('matches') is True for r in result),'mismatch',sum(r.get('matches') is False for r in result),'unrun',sum('unrun' in r for r in result),flush=True)
def cases():
 previous=read('2288')['results']
 actual=cmd(['cases',str(audit/'2288/c13-cases.toml'),'--tcl-bin',str(binary),'--server-bin',str(server)])
 (out/'2288-raw.json').write_text(json.dumps(actual,indent=2))
 current={(r['case'],r['dialect'],r['check']):r for r in actual['results']}
 write('2288',[dict(expected=r,actual=current.get((r['case'],r['dialect'],r['check'])),matches=current.get((r['case'],r['dialect'],r['check']))==r) for r in previous])
def editor(i,row):
 issue,case,profile,evidence=[row[k] for k in ('issue','case','profile','evidence')]
 sources=rc/'rc-editor-controls/repros'
 short={'2166:exact':'two-word-statics','2166:shebang':'shebang','2728:unknown-method':'2728-unknown'}
 if issue in (2242,2532):
  folder=out/'editor'/str(i)
  packs=folder/'.tcl-lsp'
  packs.mkdir(parents=True,exist_ok=True)
  files=inputs/'sources'
  pack='cad.tclspec' if issue==2242 else 'demo.tclspec'
  shutil.copyfile(files/pack,packs/pack)
  filename='bad.tcl' if issue==2242 else 'use.tcl'
  file=Path(shutil.copyfile(files/filename,folder/filename))
  if issue==2242: shutil.copyfile(files/'tclpkg.tcl',folder/'tclpkg.tcl')
  if issue==2532 and 'no-lib' not in case: shutil.copyfile(files/'lib.tcl',folder/'lib.tcl')
  with h.LspSession(folder,server) as s:
   if issue==2532 and '-True-' in case: s.open(folder/'lib.tcl','tcl')
   uri=s.open(file,profile)
   h.op_diagnostics(s,uri,settle=True)
   if issue==2242:
    hovers={name:h.op_hover(s,uri,dict(line0=2,col0=col)) for name,col in [('command',0),('subcommand',4)]}
    return dict(expected=evidence,actual=hovers,matches=hovers==evidence)
   actual=[kind for line,col,text,kind in token_rows(s,uri,file) if (line,col,text)==(0,0,'MyDef')]
   return dict(expected=evidence,actual=actual,matches=actual==evidence)
 source=sources/(short.get(f'{issue}:{case}',case.split('-method ')[0])+'.tcl')
 if issue==2166 and case=='exact': source=inputs/'sources'/'2166-exact.tcl'
 if case.startswith('exact') and issue in (2265,2497,2507,2573,2574,2728): source=inputs/'sources'/f'{issue}-exact.tcl'
 if case.endswith('.test'): source=inputs/'sources'/case
 if not source.exists(): raise ValueError('Exact sourced editor fixture not yet available in runner')
 file=scope('editor',i,source)
 with h.LspSession(file.parent,server) as s:
  uri=s.open(file,profile)
  diag=h.op_diagnostics(s,uri,settle=True)
  if issue==2265:
   actual=[list(t) for t in token_rows(s,uri,file) if t[2] in ('length','abcdef')]
   return dict(expected=evidence,actual=actual,matches=actual==evidence)
  if issue==2507:
   expected=sorted(signature(evidence['positions'],0))
   actual=sorted(r for r in signature(diag['diagnostics'],0) if r[2] in ('O111','W100'))
   at=sorted({(r[0],r[1]) for r in expected})
   counts=[]
   for line,col in at:
    point=dict(line=line,character=col)
    actions=h.op_code_action(s,uri,dict(start=point,end=point))["actions"]
    counts.append(len(actions))
   return dict(expected=[expected,evidence['action_counts']],actual=[actual,counts],matches=actual==expected and counts==evidence['action_counts'])
  if issue==2287:
   tokens=token_rows(s,uri,file)
   actual=sum(t[2] in ('-body','-result') and t[3]=='decorator' for t in tokens)
   return dict(expected=evidence,actual=actual,matches=actual==evidence)
  if isinstance(evidence,list) and issue in (2574,2166,2728):
   codes={2574:{'W002'},2166:{'W002','W123','W302','E003','E002'},2728:{'W308'}}[issue]
   actual=sorted(x for x in signature(diag['diagnostics'],0) if x[2] in codes)
   expected=sorted(signature(evidence,0))
   return dict(expected=expected,actual=actual,matches=actual==expected)
  if isinstance(evidence,dict) and 'lenses' in evidence:
   expected=evidence['lenses'][0]
   raw=h.op_code_lens(s,uri)
   matches=[r for r in raw['lenses'] if r['text']==expected['text']]
   loc={k:expected[k] for k in ('line0','col0','end_line0','end_col0','count','refs_excl_decl','agree')}
   refs=h.op_references(s,uri,dict(line0=expected["line0"],col0=expected["col0"]))
   fields=('line0','col0','end_line0','end_col0','text')
   positions=lambda data:[tuple(r[k] for k in fields) for r in data['locations']]
   return dict(expected=loc,actual=matches,references=refs,matches=len(matches)==1 and all(matches[0].get(k)==v for k,v in loc.items()) and positions(refs)==positions(evidence['references']))
  raise ValueError('Historical probe method has no validated adapter')
def token_rows(s,uri,file):
 # Use the legend announced by the same server to decode LSP delta positions.
 payload=s.request('textDocument/semanticTokens/full',{'textDocument':{'uri':uri}}) or {}
 legend=s.init_result["capabilities"]["semanticTokensProvider"]["legend"]["tokenTypes"]
 line=col=0
 source=file.read_text().splitlines()
 for dl,dc,size,kind,_ in zip(*[iter(payload.get('data',[]))]*5):
  line+=dl
  col=dc if dl else col+dc
  text=source[line].encode('utf-16-le')[col*2:(col+size)*2].decode('utf-16-le')
  yield line,col,text,legend[kind]
def pack(i,row):
 import re
 folder=out/'pack'/str(i)
 folder.mkdir(parents=True,exist_ok=True)
 report=(inputs/'2181-report.md').read_text()
 spec, routed=re.findall(r"```tcl\n(.*?)```",report,re.S)[:2]
 if row.get('workspace')!='2181-unloaded':
  packs=folder/'.tcl-lsp'
  packs.mkdir(exist_ok=True)
  (packs/'bugrepro.tclspec').write_text(spec)
 file=folder/row['fixture']
 source=routed if file.name=='probe_dir.tcl' else routed.split('\n',1)[1]
 file.write_text(source)
 with h.LspSession(folder,server) as s:
  uri=s.open(file,'tcl')
  def snapshot():
   diag=h.op_diagnostics(s,uri,settle=True)
   tokens=['%s=%s'%(r[2],r[3]) for r in token_rows(s,uri,file)]
   return {'codes':[r['code'] for r in diag['diagnostics']], 'tokens':'  '.join(tokens),
           'positions':signature(diag['diagnostics'],0)}
  if row['method']=='reporter-session':
   first=snapshot()
   s.client.send_notification('textDocument/didChange',{'textDocument':{'uri':uri,'version':2},'contentChanges':[{'text':source+'\n'}]})
   s.texts[uri]=source+'\n'
   second=snapshot()
   s.request('workspace/executeCommand',{'command':'tcl-lsp.setSessionDialectOverride','arguments':['tcl9.0']})
   third=snapshot()
   actual=[first,second,third]
   expected=[{'codes':x['codes'],'tokens':x['tokens'].split(' :: ',1)[1]} for x in row['snapshots'].values()]
   return dict(expected=expected,actual=actual,matches=all(a['codes']==b['codes'] and a['tokens']==b['tokens'] for a,b in zip(actual,expected,strict=True)))
  effective=s.request('workspace/executeCommand',{'command':'tcl-lsp.getEffectiveConfig','arguments':[uri]})
  first=snapshot()
  s.client.send_notification('textDocument/didClose',{'textDocument':{'uri':uri}})
  s.texts.pop(uri)
  uri=s.open(file,'tcl')
  reopened=snapshot()
  wanted=[signature(row[key]['diagnostics'],0) for key in ('first','reopened')]
  return dict(expected=dict(dialect=row['dialect'],positions=wanted),actual=dict(dialect=effective.get('dialect'),first=first,reopened=reopened),matches=effective.get('dialect')==row['dialect'] and [first['positions'],reopened['positions']]==wanted)

if __name__=='__main__':
 if not (binary.is_file() and server.is_file()): sys.exit('Awaiting release binaries')
 os.chdir(root)
 products=[h.binary_info(p,h.newest_source()) for p in (binary,server)]
 h.check_fresh(products,True)
 def digest(path):
  with path.open('rb') as f: return hashlib.file_digest(f,'sha256').hexdigest()
 (out/'provenance.json').write_text(json.dumps(dict(revision=subprocess.check_output(['git','rev-parse','HEAD'],text=True).strip(),version=subprocess.check_output([binary,'--version'],text=True).strip(),products=products,sha256=[digest(p) for p in (binary,server)]),indent=2))
 for group in sys.argv[1:] or ['completion','2288','editor','pack']:
  if group=='completion': matrix(group,read('2733'),completion)
  if group=='2288':
   try: cases()
   except Exception as e: write('2288',[dict(expected=r,unrun=str(e)) for r in read('2288')['results']])
  if group=='editor': matrix(group,read('editor'),editor)
  if group=='pack': matrix(group,read('2181'),pack)

 if all_results:
  counts={g:{'pass':sum(r.get('matches') is True for r in rows), 'mismatch':sum(r.get('matches') is False for r in rows), 'unrun':sum('unrun' in r for r in rows)} for g,rows in all_results.items()}
  (out/'summary.json').write_text(json.dumps(counts,indent=2)+'\n')
  sys.exit(any(row.get('matches') is not True for rows in all_results.values() for row in rows))
