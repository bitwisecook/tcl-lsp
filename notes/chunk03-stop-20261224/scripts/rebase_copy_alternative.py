import re
R='/home/user/base-rust/rust/tcl-compiler/src/'
def sub(p,a,b,n=1):
    s=open(R+p).read(); assert s.count(a)==n,(p,a,s.count(a)); open(R+p,'w').write(s.replace(a,b))
p='lattice_rebase.rs'; s=open(R+p).read()
cut=s.index('#[cfg(test)]\nmod tests'); s,t=s[:cut],s[cut:]
s=s.replace('delta: i64','delta: Shift')
s=s.replace('''pub(crate) fn rebase_function_unit(fu: &mut FunctionUnit, delta: Shift) {
    if delta == 0 {
        return;
    }
''','''pub(crate) fn rebase_function_unit(fu: &mut FunctionUnit, delta: i64) {
    if delta == 0 {
        return;
    }
    let delta = Shift::document(delta);
''')
a=s.index('/// A carried position ([`crate::carried`]) is not'); b=s.index('fn shift_opt(')
s=s[:a]+'''/// How far positions move.
#[derive(Clone, Copy)]
struct Shift {
    /// Positions in the document.
    document: i64,
    /// Positions of carried scripts ([`crate::carried`]), which do not move
    /// with the document.
    carried: i64,
}

impl Shift {
    const fn document(delta: i64) -> Self {
        Self {
            document: delta,
            carried: 0,
        }
    }

    /// `position`, which belongs with `anchor`, after the move.
    fn apply(self, position: u32, anchor: u32) -> u32 {
        let delta = if crate::carried::is_carried_position(anchor) {
            self.carried
        } else {
            self.document
        };
        // Offsets are `u32`; a move past either end is degenerate and clamps.
        u32::try_from((i64::from(position) + delta).max(0)).unwrap_or(u32::MAX)
    }
}

fn shift(span: &mut Span, delta: Shift) {
    let anchor = span.start();
    *span = Span::new(delta.apply(anchor, anchor), delta.apply(span.end(), anchor));
}

'''+s[b:]
a=s.index('/// Shift an absolute expression-text anchor'); b=s.index('fn rebase_tokens(')
s=s[:a]+'''/// Shift an absolute expression-text anchor (`expr_base` / `condition_base`).
fn shift_base(base: &mut Option<u32>, delta: Shift) {
    if let Some(base) = base {
        *base = delta.apply(*base, *base);
    }
}

'''+s[b:]
s=s.replace('rebase_script(','shift_script(').replace('''pub fn shift_script(script: &mut Script, delta: Shift) {
    if delta == 0 {
        return;
    }
''','''pub fn rebase_script(script: &mut Script, delta: i64) {
    if delta != 0 {
        shift_script(script, Shift::document(delta));
    }
}

/// [`rebase_script`] for a copy, whose carried scripts move by `carried`.
pub(crate) fn rebase_copy(script: &mut Script, document: i64, carried: i64) {
    shift_script(script, Shift { document, carried });
}

fn shift_script(script: &mut Script, delta: Shift) {
''')
open(R+p,'w').write(s+t)
p='inline_uplevel.rs'; s=open(R+p).read()
a=s.index('/// A copy of a passthrough procedure\'s body'); b=s.index('#[cfg(test)]\nmod tests')
s=s[:a]+'''/// A copy of a passthrough procedure's body at positions of its own: one
/// caller's facts must not edit text every caller runs (#3289). The carried
/// scripts inside it get positions of their own too.
fn carried_copy(body: &Script, next: &mut u32) -> Script {
    let mut document: Option<(u32, u32)> = None;
    let mut carried: Option<(u32, u32)> = None;
    crate::ir::for_each_statement(body, &mut |stmt| {
        let span = stmt.span();
        let extent = if crate::carried::is_carried(span) {
            &mut carried
        } else {
            &mut document
        };
        let (start, end) = extent.unwrap_or((span.start(), span.end()));
        *extent = Some((start.min(span.start()), end.max(span.end())));
    });
    let mut place = |extent: Option<(u32, u32)>| {
        extent.map_or(0, |(start, end)| {
            let delta = i64::from(*next) - i64::from(start);
            *next = crate::carried::after(*next, (end - start) as usize);
            delta
        })
    };
    let (document, carried) = (place(document), place(carried));
    let mut copy = body.clone();
    crate::lattice_rebase::rebase_copy(&mut copy, document, carried);
    copy
}

'''+s[b:]
open(R+p,'w').write(s)
sub(p,'lower_literal_script(literal, offset, namespace, registry);','lower_literal_script(literal, offset, namespace, registry, next);')
sub(p,'''/// the callsite's brace-literal body before splicing.
''','''/// the callsite's brace-literal body before splicing. A carried script inside
/// it goes at `next`.
''')
sub(p,'''    registry: &CommandRegistry,
) -> Script {
    let mut lowerer = Lowerer::with_config(
        registry,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
    );
    lowerer.lower_into_script_at(literal, offset, namespace)
}''','''    registry: &CommandRegistry,
    next: &mut u32,
) -> Script {
    let mut lowerer = Lowerer::with_config(
        registry,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
    );
    let (script, free) = lowerer.lower_into_script_at(literal, offset, *next, namespace);
    *next = free;
    script
}''')
sub('lowering/mod.rs','''    /// module's source, so its statements keep their place there.
    pub(crate) fn lower_into_script_at(
        &mut self,
        source: &str,
        offset: u32,
        namespace: &str,
    ) -> Script {
        self.lower_body(source, offset, namespace)
    }''','''    /// module's source, so its statements keep their place there. The carried
    /// scripts it holds go from `carried` up; the next free position is
    /// returned with it.
    pub(crate) fn lower_into_script_at(
        &mut self,
        source: &str,
        offset: u32,
        carried: u32,
        namespace: &str,
    ) -> (Script, u32) {
        self.next_carried = carried;
        let script = self.lower_body(source, offset, namespace);
        (script, self.next_carried)
    }''')
