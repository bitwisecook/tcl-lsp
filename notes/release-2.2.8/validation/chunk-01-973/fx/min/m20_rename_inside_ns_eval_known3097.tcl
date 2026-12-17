namespace eval n {proc moved {} {return 1}}
namespace eval n {rename moved {}}
namespace eval n {moved}
