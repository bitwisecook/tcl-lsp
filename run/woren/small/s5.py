"""As s4.py, with the class in lib.tcl and the list in main.tcl: python3 small/s5.py SERVER 8.6"""
import sys,os;sys.path.insert(0,os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from renlib import add,main,NEW
NEW[0]=lambda f,w:[('case','Zfresh' if w[0].islower() else 'zfresh')]
H='--- lib.tcl\noo::class create C {\n method Hid {} {puts h}\n method go {} {puts g}\n%s}\n%s--- main.tcl\nsource [file join [file dirname [info script]] lib.tcl]\n'
for n,a,b in(('plain','',''),('filter',' method tap args {next {*}$args}\n filter tap\n',''),('subclass','','oo::class create D {\n superclass C\n}\n')):
    h=H%(a,b)
    add(n+'-class-list',h+'puts [llength [info class methods C]]\n','Hid go')
    add(n+'-object-list',h+'set o [C new]\nputs [llength [info object methods $o -all]]\n','Hid go')
    add(n+'-call',h+'[C new] go\n','go')
    add(n+'-export',h+'set o [C new]\noo::objdefine $o {export Hid}\n$o Hid\n','Hid')
if __name__=='__main__':main()
