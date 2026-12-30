"""A rename that changes the first letter's case hides or shows the method; lists of methods then differ: python3 small/s4.py SERVER 8.6"""
import sys,os;sys.path.insert(0,os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from renlib import add,main,NEW
NEW[0]=lambda f,w:[('case','Zfresh' if w[0].islower() else 'zfresh')]
H='oo::class create C {\n method Hid {} {puts h}\n method go {} {puts g}\n}\n'
add('class-list',H+'puts [llength [info class methods C]]\n','Hid go')
add('object-list',H+'set o [C new]\nputs [llength [info object methods $o -all]]\n','Hid go')
add('loop',H+'foreach m [info class methods C] {puts x}\n','Hid go')
add('call-all',H+'set o [C new]\nforeach m [info class methods C] {$o $m}\n','Hid go')
add('error-text',H+'set o [C new]\ncatch {$o nosuch} e\nputs [string length $e]\n','Hid go')
add('private-list',H+'puts [llength [info class methods C -private]]\n','Hid go')
if __name__=='__main__':main()
