# Bounded Wi-Fi fault capture

Bench tools, not startup services or energy-measurement tools. Build the recorder
with the existing Max/OrbStack ARM compiler:

```
arm-linux-gnueabi-gcc -std=c11 -Wall -Wextra -Werror -O2 -static -s \
  tools/diagnostics/kmsg-record.c -o out/round76/kmsg-record
python3 tools/diagnostics/test_kmsg_record.py
```

`kmsg-record /dev/kmsg NEW_DIRECTORY` creates a private, previously absent
capture directory. Two rotating files retain at most 512 KiB of kernel records.
Each read is written and synced before reading the next record. Native kernel
sequence numbers distinguish ordering between the two files. An overwritten
kernel-ring-buffer read is reported explicitly. SIGTERM stops a blocking read.

`kmsg-record --mark DIRECTORY LABEL` appends and syncs a checkpoint before
returning. Labels are single lines, at most 255 bytes, and the checkpoint file
has a 64 KiB cap. Use one sequential checkpoint writer per capture. Failures
are nonzero; an existing capture cannot be reopened by the recorder and erased.

On the bench device the recorder is `/root/round76-kmsg-record`, on the ext4
system partition. Avoid `/tmp`, which vanishes at reboot, and the books FAT
partition. Completed sync calls improve evidence persistence but do not prove
survival of every power failure or storage fault. A hard-locked CPU may emit no
kernel message; the last synced checkpoint can still narrow the operation.

`wifi-off-cable.sh /root/NEW_CAPTURE_DIRECTORY` requires external power absent,
lights zero, schedutil, associated Wi-Fi and the development sleep hold. Start
through Wi-Fi SSH with nohup and with the owner available for USB recovery. It
stops Wi-Fi, takes 65 rounds of four battery readings with before/after markers,
and restores the radio. The saved Wi-Fi switch remains on so a watchdog reboot
can reconnect. No saved power settings change. An ordinary exit stops the
recorder; no service starts it on the next boot. Verify association/DHCP and
storage state afterward; helper return alone is not proof of reconnection.

Synchronous checkpoint I/O changes power draw and timing. These results are
functional diagnostics, not energy or battery-life estimates. The script's
init-level radio stop also omits the persisted-switch write from the original
failed probe. Do not call a clean result a reproduction of every original
condition. Read docs/power/wifi-watchdog-investigation.md for evidence and limits.
