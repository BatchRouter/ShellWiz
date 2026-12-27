: > $T/missing
[ -n "$MISSING" ] && echo locale > $T/missing
printf 'export EDITOR=nano\nLANG=en_US.UTF-8\n' > $HOME/.xsessionrc
