# The second half of all settings pages.
for id in shortcuts accounts passwords lock greeter privacy language clock access \
    power boot updates sources storage disks hardware backup changes problems \
    shell windows about; do
    search "$id"
    shot "$id"
done
