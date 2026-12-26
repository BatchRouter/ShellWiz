window_manager
cp -r $S/../../target/qt-root/usr $T/usr; q=$T/usr
mkdir -p $T/qt
printf '[Colors:Window]\nBackgroundNormal=200,0,0\n[Colors:Button]\nBackgroundNormal=0,200,0\n' >$T/qt/kdeglobals
for v in 5 6; do
  mv $q/lib/x86_64-linux-gnu/qt6/plugins/platformthemes $T/qt/gone 2>/dev/null
  for t in kde; do
  for d in X-Cinnamon Wiz:GNOME Wiz; do
  XDG_CURRENT_DESKTOP=$d QT_DEBUG_PLUGINS=0 QT_QPA_PLATFORMTHEME=$t KDE_SESSION_VERSION=5 XDG_CONFIG_DIRS=$T/qt:/etc/xdg PYTHONPATH=$q/lib/python3/dist-packages LD_LIBRARY_PATH=$q/lib/x86_64-linux-gnu QT6P=1 \
    QT_PLUGIN_PATH=$([ $v = 6 ] && echo $q/lib/x86_64-linux-gnu/qt6/plugins) python3 -c "
from PyQt$v.QtWidgets import QApplication
a=QApplication([]); p=a.palette()
print($v,'$d',p.window().color().name(),p.button().color().name(),a.style().objectName(),a.font().toString())
" 2>&1
  done
  done
done
