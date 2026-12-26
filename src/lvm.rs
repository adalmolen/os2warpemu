//! OS/2 Logical Volume Manager data. OS/2 Warp 4.5 gives a partition a drive
//! letter only when the last sector of its track 0 holds a drive letter
//! assignment table (DLAT). New hard disks and the host folder disk get one,
//! so that they can be used without running the LVM tool first.

use crate::disk::Disk;

const SPT: u32 = 63;
/// The table is in the last sector of the track with the partition table.
pub const TABLE_LBA: u32 = SPT - 1;

const MBR_CODE: &[u8] = include_bytes!("boot/mbr.bin");

/// The one volume of a disk.
pub struct Volume<'a> {
    pub disk_name: &'a str,
    pub name: &'a str,
    pub letter: u8,
    /// offered by OS/2's installation program
    pub installable: bool,
    /// first sector and number of sectors
    pub start: u32,
    pub size: u32,
    /// disk, volume and partition serial numbers are derived from this
    pub serial: u32,
}

/// CRC-32 (reflected, start value all ones) without the final inversion.
fn crc(data: &[u8]) -> u32 {
    data.iter().fold(!0u32, |mut c, &b| {
        c ^= b as u32;
        for _ in 0..8 {
            c = (c >> 1) ^ if c & 1 != 0 { 0xEDB8_8320 } else { 0 };
        }
        c
    })
}

/// Drive letter assignment table for a disk with the given BIOS geometry.
/// `boot_serial` is the serial number of the disk the PC starts from.
pub fn table(v: &Volume, cyls: u32, heads: u32, boot_serial: u32) -> [u8; 512] {
    let mut t = [0u8; 512];
    let name = |t: &mut [u8], at: usize, s: &str| {
        let n = s.len().min(19);
        t[at..at + n].copy_from_slice(&s.as_bytes()[..n]);
    };
    let words = [
        (0, 0x424D_5202),
        (4, 0x4446_4D50),
        (12, v.serial),
        (16, boot_serial),
        (24, cyls),
        (28, heads),
        (32, SPT),
        // first entry: the partition in the first slot of the partition table
        (60, v.serial.wrapping_add(1)),
        (64, v.serial.wrapping_add(2)),
        (68, v.size),
        (72, v.start),
    ];
    for (at, w) in words {
        t[at..at + 4].copy_from_slice(&w.to_le_bytes());
    }
    name(&mut t, 36, v.disk_name);
    t[77] = v.installable as u8;
    t[78] = v.letter;
    name(&mut t, 80, v.name);
    name(&mut t, 100, v.name);
    let c = crc(&t);
    t[8..12].copy_from_slice(&c.to_le_bytes());
    t
}

/// Partition table entry; cylinders above 1023 are written as 1023.
pub fn partition(active: bool, kind: u8, start: u32, size: u32, heads: u32) -> [u8; 16] {
    let mut p = [0u8; 16];
    let chs = |lba: u32| -> [u8; 3] {
        let c = (lba / (heads * SPT)).min(1023);
        [(lba / SPT % heads) as u8, (lba % SPT + 1) as u8 | ((c >> 8) as u8) << 6, c as u8]
    };
    p[0] = if active { 0x80 } else { 0 };
    p[1..4].copy_from_slice(&chs(start));
    p[4] = kind;
    p[5..8].copy_from_slice(&chs(start + size - 1));
    p[8..12].copy_from_slice(&start.to_le_bytes());
    p[12..16].copy_from_slice(&size.to_le_bytes());
    p
}

/// The serial number of the disk OS/2 starts from, as kept in the table of
/// hard disk C:.
fn boot_serial(disk: &mut Disk) -> Option<u32> {
    let mut t = [0u8; 512];
    let word = |t: &[u8; 512], at: usize| u32::from_le_bytes([t[at], t[at + 1], t[at + 2], t[at + 3]]);
    (disk.read(TABLE_LBA, &mut t) && word(&t, 0) == 0x424D_5202 && word(&t, 4) == 0x4446_4D50).then(|| word(&t, 16))
}

/// Give the host folder disk its table (drive D:). LVM only accepts the
/// drive letters of a disk that belongs to the same boot disk as C:.
pub fn write_host_table(c: &mut Disk, host: &mut Disk, cyls: u32, heads: u32) {
    let Some(boot) = boot_serial(c) else { return };
    let mut mbr = [0u8; 512];
    if !host.read(0, &mut mbr) {
        return;
    }
    let word = |at: usize| u32::from_le_bytes([mbr[at], mbr[at + 1], mbr[at + 2], mbr[at + 3]]);
    let v = Volume { disk_name: "[ HOST ]", name: "HOST", letter: b'D', installable: false, start: word(454), size: word(458), serial: 0x4857_0001 };
    let t = table(&v, cyls, heads, boot);
    if let Some(m) = &mut host.mem {
        m.write(TABLE_LBA as u64 * 512, &t);
    }
}

/// Partition a new hard disk: one active primary partition that fills the
/// disk, volume C:, which the OS/2 installation program offers to install
/// on. It still has to be formatted (OS/2 and DOS Setup both do that).
pub fn prepare(disk: &mut Disk, cyls: u32, heads: u32, serial: u32) -> bool {
    let size = cyls * heads * SPT - SPT;
    let mut mbr = [0u8; 512];
    mbr[..MBR_CODE.len()].copy_from_slice(MBR_CODE);
    mbr[446..462].copy_from_slice(&partition(true, 0x06, SPT, size, heads));
    mbr[510..].copy_from_slice(&[0x55, 0xAA]);
    let v = Volume { disk_name: "[ D1 ]", name: "OS2", letter: b'C', installable: true, start: SPT, size, serial };
    disk.write(0, &mbr) && disk.write(TABLE_LBA, &table(&v, cyls, heads, serial))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The checksum of a table written by OS/2 Warp 4.52's own LVM tool.
    #[test]
    fn checksum_as_os2() {
        let mut t = [0u8; 512];
        let mut put = |at: usize, b: &[u8]| t[at..at + b.len()].copy_from_slice(b);
        put(0, &[0x02, 0x52, 0x4D, 0x42, 0x50, 0x4D, 0x46, 0x44]);
        put(12, &[0x44, 0xEC, 0xCB, 0x53, 0x44, 0xEC, 0xCB, 0x53, 0, 0, 0, 0, 0xFF, 3, 0, 0, 0x40, 0, 0, 0, 0x3F, 0, 0, 0]);
        put(36, b"[ D1 ]");
        put(60, &[0xA6, 0x3A, 0xF3, 0xA1, 0x1F, 0x02, 0x24, 0x3C, 0x80, 0xE0, 0x3E, 0, 0xC0, 0x0F, 0, 0, 1, 1, 0x43, 0]);
        put(80, b"OS2");
        put(100, b"[ A ]");
        put(124, &[0xE4, 0x57, 0xA0, 0x2E, 0x81, 0x0F, 0, 0, 0x3F, 0, 0, 0]);
        put(160, b"[ BOOT MANAGER ]");
        assert_eq!(crc(&t), 0x8A09_E6E5);
    }

    #[test]
    fn partition_entry() {
        let size = 1023 * 64 * 63 - 63;
        assert_eq!(partition(true, 6, 63, size, 64)[..8], [0x80, 1, 1, 0, 6, 63, 0xFF, 0xFE]);
    }
}
