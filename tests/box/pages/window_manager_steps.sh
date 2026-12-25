# What the mouse and the keyboard do with a window. Read by raw_window_manager.sh.
WIZ_WINDOWS=$(sed -n 's/^WIZ_WINDOWS=//p' "$T/windows.log")
export WIZ_WINDOWS
desk() { "$S/desk.py" "$@"; }
# at NAME PLACE: a point in a window of our desktop, which starts at 0,0 here.
at() { desk at "$@"; }
name=Terminal
desk list
# shellcheck disable=SC2046
{
    "$XT" click $(at $name header) sleep .3
    desk is $name active
    from=$(at $name header)
    "$XT" drag $from 300 420; desk is $name free
    picture 4-moved
    "$XT" drag $(at $name header) 0 400; desk is $name left
    picture 5-left-half
    "$XT" drag $(at $name header) 1439 400; desk is $name right
    "$XT" drag $(at $name header) 700 0; desk is $name whole
    picture 6-whole
    # Pulling it away gives the old size back.
    "$XT" drag $(at $name header) 700 300; desk is $name free
    before=$(at $name right)
    "$XT" drag $before 1200 ${before#* }; desk is $name wider 500
    picture 7-wider
    "$XT" click $(at $name maximize) sleep .4; desk is $name maximized
    picture 8-maximized
    "$XT" dclick $(at $name header) sleep .4; desk is $name free
    "$XT" click $(at $name minimize) sleep .4; desk is $name minimized
    picture 9-minimized
    # The calculator covers the small window, so it goes first.
    "$XT" click $(at calc close) sleep .8; desk is calc gone
    "$XT" click $(at xeyes header) sleep .3; desk is xeyes active
    "$XT" key Alt_L+F4 sleep .5; desk is xeyes gone
    picture 10-closed
}
desk list
true
