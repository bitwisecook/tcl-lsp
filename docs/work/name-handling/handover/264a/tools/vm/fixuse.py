#!/usr/bin/env python3
"""fixuse.py FILES... : map known public names in crate::/super:: paths; split braced crate/super imports."""
import re,sys
PUB={'Value':'tcl_vm::Value','Vm':'tcl_vm::Vm','Code':'tcl_runtime_api::Code','Completion':'tcl_runtime_api::Completion',
 'NativeObjectLifetimeLease':'tcl_vm::NativeObjectLifetimeLease','TclError':'tcl_vm::TclError','TclHostFailure':'tcl_vm::TclHostFailure',
 'ok':'crate::unit_prelude::ok','err':'crate::unit_prelude::err','NativeCommand':'tcl_vm::NativeCommand',
 'VarId':'tcl_runtime_api::VarId','NsId':'tcl_runtime_api::NsId','CommandSlot':'tcl_runtime_api::CommandSlot','FrameId':'tcl_runtime_api::FrameId',
 'ROOT_NS':'tcl_runtime_api::ROOT_NS','GLOBAL_FRAME':'tcl_runtime_api::GLOBAL_FRAME','NameBytes':'tcl_core_types::NameBytes',
 'CompileService':'tcl_runtime_api::CompileService','ModuleAsm':'tcl_bytecode::ModuleAsm','NumericEnvironment':'tcl_platform::NumericEnvironment',
 'NativeCIntegerAbi':'tcl_platform::NativeCIntegerAbi','DefaultHost':None}
def mapname(n):
    return PUB.get(n)
def fix_use(m):
    prefix,body=m.group(1),m.group(2)
    items=[i.strip() for i in body.split(',') if i.strip()]
    out=[]; rest=[]
    for it in items:
        base=it.split(' as ')[0].strip()
        if base in PUB and PUB[base]:
            alias=(' as '+it.split(' as ')[1].strip()) if ' as ' in it else ''
            out.append('use '+PUB[base]+alias+';')
        else: rest.append(it)
    if rest: out.append('use '+prefix+'{'+', '.join(rest)+'};')
    return '\n'.join(out)
for p in sys.argv[1:]:
    s=open(p).read()
    s=re.sub(r'use ((?:crate|super(?:::super)*)(?:::[a-z_]+)*::)\{([^{}]*)\};',fix_use,s)
    def single(m):
        n=m.group(2); return 'use '+PUB[n]+';' if PUB.get(n) else m.group(0)
    s=re.sub(r'use ((?:crate|super(?:::super)*)(?:::[a-z_]+)*)::(\w+);',single,s)
    s=re.sub(r'\b(?:crate|super(?:::super)*)::(?:interp::)?(Value|Vm|Code|Completion|NativeObjectLifetimeLease|ok|err)\b(?!::)',lambda m: PUB[m.group(1)],s)
    s=re.sub(r'\bcrate::value::(Value|NativeObjectLifetimeLease)\b',lambda m: PUB[m.group(1)],s)
    open(p,'w').write(s)
