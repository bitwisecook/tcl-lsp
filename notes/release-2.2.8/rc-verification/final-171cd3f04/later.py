"""External reports closed since 20 December 2026: replay on the candidate. python3 later.py SRC TCLMEASURE"""
import sys,os,json,importlib.util,subprocess,tempfile
from pathlib import Path
src=Path(sys.argv[1]).resolve();probe=src/'.claude/skills/tcl-probe/tcl_probe.py';T=src/'target/release/tcl';S=src/'target/release/tcl-lsp-server'
sys.dont_write_bytecode=True
sp=importlib.util.spec_from_file_location('tcl_probe',probe);h=importlib.util.module_from_spec(sp);sys.modules[sp.name]=h;sp.loader.exec_module(h)
def tokens(text,profile='tcl9.0'):
    d=Path(tempfile.mkdtemp());f=d/'x.tcl';f.write_text(text)
    with h.LspSession(d,S) as s:
        u=s.open(f,profile);h.op_diagnostics(s,u,settle=True)
        p=s.request('textDocument/semanticTokens/full',{'textDocument':{'uri':u}}) or {};L=s.init_result['capabilities']['semanticTokensProvider']['legend']['tokenTypes']
    out=[];l=c=0;src_=text.splitlines()
    for a,b,n,k,_ in zip(*[iter(p.get('data',[]))]*5):
        l+=a;c=b if a else c+b;out.append((src_[l][c:c+n],L[k]))
    return out
def diag(text,profile,suffix='.tcl'):
    f=Path(tempfile.mkdtemp())/('x'+suffix);f.write_text(text)
    return [(d['code'],d.get('line1')) for d in json.loads(subprocess.run([sys.executable,str(probe),'diag',str(f),'--tcl-bin',str(T),'--dialect',profile,'--show-suppressed','--json'],capture_output=True,text=True).stdout)['diagnostics']]
def show(n,ok,what):print(n,'pass' if ok else 'MISMATCH',what)
for p in ('tcl8.6','tcl9.0'):
    w=[x for x in diag(Path(sys.argv[2]).read_text(),p) if x[0]=='W210'];show(2290,not w,f'{p} W210 {w}')
t=tokens('''ttk::style theme settings equilux {
    ttk::style map Treeview -background {{selected focus} #356893 selected #48596a}\\
        -foreground {{selected focus} #ffffff selected #e0e0e0}
    ttk::style configure SplitlayoutLeaf.TFrame -bordercolor $::ttk::theme::equilux::colors(-window)\\
        -focuscolor $::ttk::theme::equilux::colors(-focuscolor)
}
''');show(3137,{('map','keyword'),('configure','keyword'),('$::ttk::theme::equilux::colors(-window)','variable')}<=set(t) and ('ttk::style map','string') not in t,t)
t=tokens('''# tcl-lsp: stubs-begin
# tcl-lsp: stub ::fwk::test_step {description command:body}
# tcl-lsp: stubs-end

proc ::fwk::test_step {description command} {
    uplevel 1 $command
}

::fwk::test_step "Example" {
    set value 10
    puts $value
}
''');show(3227,('set','function') in t and ('puts','function') in t,t[-6:])
for x,want in (('set_property -dict {PACKAGE_PIN A1 IOSTANDARD LVCMOS33} [get_ports clk]\n',0),('set_property IOSTANDARD LVCMOS33 [get_ports clk]\n',0),('set_property IOSTANDARD\n',1)):
    d=[c for c in diag(x,'xilinx-eda-tcl') if c[0] in('E002','E003')];show(3546,bool(d)==bool(want),(x.strip(),d))
t=tokens('''oo::class create E {method deletetab {page} {return 1}}
set Layout [E new]
oo::objdefine $Layout ::oo::objdefine::method deletetab {page} {
    variable Editor
    set restore [expr {[string first a b] == 0}]
    if {$restore} {
        return 0
    }
    next $page
    return 1
}
''');show(3582,{('variable','keyword'),('set','function'),('if','keyword'),('next','keyword'),('restore','variable')}<=set(t),[x for x in t if x[0] in('variable','set','if','next','return','Editor','restore')])
f=Path(tempfile.mkdtemp())/'x.tcl';f.write_text('set a 1 ;# one\nset bb 2 ;\nproc p {} {\n    set x 1   ;# note\n    return $x\n}\n')
o=subprocess.run([str(T),'format',str(f)],capture_output=True,text=True).stdout;show(3741,'set x 1' in o and any('set x 1' in l and '# note' in l for l in o.split('\n')),o)
