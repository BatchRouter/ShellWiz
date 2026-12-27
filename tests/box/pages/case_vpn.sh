printf '11111111-1111-1111-1111-111111111111:vpn:no::Work\\: head office\n22222222-2222-2222-2222-222222222222:wireguard:no::home\n' > $T/vpn.state
KF=$XDG_CONFIG_HOME/glib-2.0/settings/keyfile
search vpn; sleep 1.5; shot 1
case "$(cat $T/vpn.case 2>/dev/null)" in
refused)
  at 802 164 2; shot 4 ;;                            # no password agent (vpn.refused is there)
absent) : ;;
proxy)
  at 361 402 1; shot 6
  at 430 ${HY:-437}; $XT type proxy.example sleep .3; at 660 ${HY:-437}; $XT type 8080 sleep .5; shot 7; at 288 627 2; shot 8; cat $KF > $T/vpn.keyfile ;;
*)
  at 802 164 2; shot 2                               # connected
  at 317 299 2.5; shot 3                             # import
  at 925 164 1; shot 5 ;;                            # remove asks
esac
