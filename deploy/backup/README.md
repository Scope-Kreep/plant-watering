# Database backups

The app keeps everything in `/var/lib/plant-web/data.db` on the Pi (the
`WorkingDirectory` of `plant-web.service`). It is backed up in two ways:

| When | Where | Kept | Set up by |
| --- | --- | --- | --- |
| Every night at about 03:30 | `/var/lib/plant-web/backups/data-YYYY-MM-DD.db` | 14 newest | this folder, installed by hand |
| Before every deploy | `/opt/plant/backups/predeploy-<time>/` | 5 newest | `.github/workflows/deploy.yml` |

Both are on the Pi's SD card. They protect against a broken database, a bad
migration and deleted data, but not against the SD card itself failing.

## Install the nightly copy

Run on the Pi from a checkout of this repository:

```sh
sudo install -m 755 deploy/backup/plant-db-backup.py /usr/local/bin/
sudo install -m 644 deploy/backup/plant-db-backup.service deploy/backup/plant-db-backup.timer /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now plant-db-backup.timer
```

Take a copy right away to check that it works:

```sh
sudo systemctl start plant-db-backup.service
sudo journalctl -u plant-db-backup.service -n 5
ls -l /var/lib/plant-web/backups/
systemctl list-timers plant-db-backup.timer
```

## Restore a copy

```sh
sudo systemctl stop plant-web
sudo cp /var/lib/plant-web/data.db /var/lib/plant-web/data.db.before-restore
sudo cp /var/lib/plant-web/backups/data-YYYY-MM-DD.db /var/lib/plant-web/data.db
sudo rm -f /var/lib/plant-web/data.db-journal /var/lib/plant-web/data.db-wal /var/lib/plant-web/data.db-shm
sudo chown plante:plante /var/lib/plant-web/data.db
sudo systemctl start plant-web
```

For a copy from before a deploy, use `/opt/plant/backups/predeploy-<time>/data.db`
instead.
