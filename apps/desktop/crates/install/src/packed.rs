//! The program inside its setup: a resource with a header (magic, size, SHA-256, version) and then LZMS blocks, each with its
//! packed length before it.

use crate::{Fault, names::is_version, wide};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Write},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt},
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{ERROR_BAD_EXE_FORMAT, ERROR_OUTOFMEMORY, FreeLibrary, GetLastError, HMODULE},
    Storage::{
        Compression::{
            COMPRESS_ALGORITHM_LZMS, COMPRESS_INFORMATION_CLASS_BLOCK_SIZE, CloseCompressor,
            CloseDecompressor, Compress, CreateCompressor, CreateDecompressor, Decompress,
            SetCompressorInformation,
        },
        FileSystem::{FILE_SHARE_READ, GetDiskFreeSpaceExW},
    },
    System::LibraryLoader::{
        BeginUpdateResourceW, EndUpdateResourceW, FindResourceW, GetModuleHandleW,
        LOAD_LIBRARY_AS_DATAFILE_EXCLUSIVE, LoadLibraryExW, LoadResource, LockResource,
        SizeofResource, UpdateResourceW,
    },
};

const TYPE: &str = "MAPLEPACK";
const NAME: &str = "PROGRAM";
const MAGIC: &[u8; 8] = b"MAPLEP01";
/// Small enough that a progress bar has steps: 0.3 MB of the download more than 64 MB blocks, where 16 MB cost 0.9 MB.
pub(crate) const BLOCK: usize = 32 << 20;
const LARGEST: u64 = 1 << 30;

/// The program inside a setup. A resource of the file: a signature at its end does not hide it.
pub struct Packed {
    data: *const [u8],
    version: String,
    size: u64,
    hash: [u8; 32],
    blocks: usize,
    /// The setup that was loaded as data. Null: the running program's own.
    module: HMODULE,
}

// SAFETY: the bytes are a read-only mapping that lives as long as this value.
unsafe impl Send for Packed {}

impl Drop for Packed {
    fn drop(&mut self) {
        if !self.module.is_null() {
            // SAFETY: loaded by `of`, freed once, and `data` is not used after.
            unsafe { FreeLibrary(self.module) };
        }
    }
}

fn take<'a>(from: &mut &'a [u8], n: usize) -> Result<&'a [u8], Fault> {
    let (head, rest) = from.split_at_checked(n).ok_or(Fault::Damaged)?;
    *from = rest;
    Ok(head)
}

impl Packed {
    /// `data` must outlive the value.
    pub(crate) fn read(data: *const [u8], module: HMODULE) -> Result<Packed, Fault> {
        let mut packed = Packed {
            data,
            version: String::new(),
            size: 0,
            hash: [0; 32],
            blocks: 0,
            module,
        };
        // SAFETY: as said above.
        let all = unsafe { &*data };
        let mut rest = all;
        if take(&mut rest, 8)? != MAGIC {
            return Err(Fault::Damaged);
        }
        packed.size = u64::from_le_bytes(take(&mut rest, 8)?.try_into().unwrap());
        packed.hash = take(&mut rest, 32)?.try_into().unwrap();
        let length = take(&mut rest, 1)?[0] as usize;
        let version = std::str::from_utf8(take(&mut rest, length)?).map_err(|_| Fault::Damaged)?;
        if !(1..=LARGEST).contains(&packed.size) || !is_version(version) {
            return Err(Fault::Damaged);
        }
        packed.version = version.to_owned();
        packed.blocks = all.len() - rest.len();
        for _ in 0..packed.size.div_ceil(BLOCK as u64) {
            let n = u32::from_le_bytes(take(&mut rest, 4)?.try_into().unwrap());
            take(&mut rest, n as usize)?;
        }
        rest.is_empty().then_some(packed).ok_or(Fault::Damaged)
    }

    /// The one inside the running program: the unpacker's own. What it writes is what was loaded, whatever happens to its
    /// file meanwhile.
    pub fn mine() -> Result<Packed, Fault> {
        // SAFETY: the running program's own module, which is never unloaded.
        unsafe {
            let (data, _) = resource(GetModuleHandleW(null()))?;
            Packed::read(data, null_mut())
        }
    }

    /// The one inside a setup that lies here. Read as data: nothing of that file runs.
    pub fn of(setup: &Path) -> Result<Packed, Fault> {
        // Without its whole path `LoadLibraryExW` would search for it.
        let setup = std::path::absolute(setup)?;
        let length = fs::metadata(&setup)?.len();
        // SAFETY: the path ends with NUL. A module that is loaded is freed by `Packed`, or here.
        unsafe {
            let flags = LOAD_LIBRARY_AS_DATAFILE_EXCLUSIVE;
            let module = LoadLibraryExW(wide(&setup).as_ptr(), null_mut(), flags);
            if module.is_null() {
                return Err(match GetLastError() {
                    ERROR_BAD_EXE_FORMAT => Fault::Damaged,
                    e => io::Error::from_raw_os_error(e as i32).into(),
                });
            }
            let found = resource(module).and_then(|(data, size)| {
                // A cut file names a resource that reaches past its end: reading there would end the program.
                let at = data.cast::<u8>() as usize - (module as usize & !3);
                match (at as u64).checked_add(size as u64) {
                    Some(end) if end <= length => Ok(data),
                    _ => Err(Fault::Damaged),
                }
            });
            match found {
                Ok(data) => Packed::read(data, module),
                Err(e) => {
                    FreeLibrary(module);
                    Err(e)
                }
            }
        }
    }

    /// The version of the program, with its fourth number in a build for tests ("0.1.0.1737").
    pub fn version(&self) -> &str {
        &self.version
    }

    /// Bytes of the program once it is unpacked.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// Writes it to `to`, which is not there yet, checks its hash and waits until the disk has it. `step` hears the bytes
    /// written so far; false stops it. Whatever goes wrong, `to` is gone again.
    pub fn unpack(&self, to: &Path, step: &mut dyn FnMut(u64) -> bool) -> Result<(), Fault> {
        let to = std::path::absolute(to)?;
        if to
            .parent()
            .and_then(free)
            .is_some_and(|free| free < self.size + (4 << 20))
        {
            return Err(Fault::Room);
        }
        // Others may read its growing length; nobody may write, rename or delete it meanwhile.
        let file = File::options()
            .write(true)
            .create_new(true)
            .share_mode(FILE_SHARE_READ)
            .open(&to)?;
        let done = self.write(&file, step);
        drop(file);
        if done.is_err() {
            let _ = fs::remove_file(&to);
        }
        done
    }

    fn write(&self, mut file: &File, step: &mut dyn FnMut(u64) -> bool) -> Result<(), Fault> {
        // SAFETY: `data` lives as long as `self`.
        let mut rest = unsafe { &(&*self.data)[self.blocks..] };
        let mut block = vec![0; BLOCK.min(self.size as usize)];
        let mut hash = Sha256::new();
        let mut written = 0;
        let unpacker = Decompressor::new()?;
        while written < self.size {
            let n = u32::from_le_bytes(take(&mut rest, 4)?.try_into().unwrap());
            let packed = take(&mut rest, n as usize)?;
            let size = (self.size - written).min(BLOCK as u64) as usize;
            unpacker.block(packed, &mut block[..size])?;
            hash.update(&block[..size]);
            file.write_all(&block[..size])?;
            written += size as u64;
            if !step(written) {
                return Err(Fault::Stopped);
            }
        }
        if hash.finalize()[..] != self.hash[..] {
            return Err(Fault::Damaged);
        }
        file.sync_all()?;
        Ok(())
    }
}

/// Where the resource of ours lies in a loaded module, and its size.
///
/// # Safety
/// `module` is a loaded one.
unsafe fn resource(module: HMODULE) -> Result<(*const [u8], usize), Fault> {
    // SAFETY: the names end with NUL and outlive the calls.
    unsafe {
        let found = FindResourceW(module, wide(NAME).as_ptr(), wide(TYPE).as_ptr());
        if found.is_null() {
            return Err(Fault::Damaged);
        }
        let size = SizeofResource(module, found) as usize;
        let data = LockResource(LoadResource(module, found)).cast::<u8>();
        if data.is_null() {
            return Err(Fault::Damaged);
        }
        Ok((std::ptr::slice_from_raw_parts(data, size), size))
    }
}

/// Bytes free for this user in `folder`, if Windows says.
fn free(folder: &Path) -> Option<u64> {
    let mut free = 0;
    let folder = wide(folder);
    // SAFETY: the path ends with NUL; only the first number is asked for.
    let said = unsafe { GetDiskFreeSpaceExW(folder.as_ptr(), &mut free, null_mut(), null_mut()) };
    (said != 0).then_some(free)
}

struct Decompressor(*mut core::ffi::c_void);

impl Decompressor {
    fn new() -> Result<Decompressor, Fault> {
        let mut handle = null_mut();
        // SAFETY: the handle is closed once, on drop.
        if unsafe { CreateDecompressor(COMPRESS_ALGORITHM_LZMS, null(), &mut handle) } == 0 {
            return Err(io::Error::last_os_error().into());
        }
        Ok(Decompressor(handle))
    }

    fn block(&self, from: &[u8], to: &mut [u8]) -> Result<(), Fault> {
        let mut got = 0;
        // SAFETY: both buffers with their true lengths.
        let said = unsafe {
            let (into, room) = (to.as_mut_ptr().cast(), to.len());
            Decompress(
                self.0,
                from.as_ptr().cast(),
                from.len(),
                into,
                room,
                &mut got,
            )
        };
        // SAFETY: nothing to it.
        if said == 0 && unsafe { GetLastError() } == ERROR_OUTOFMEMORY {
            return Err(io::Error::from(io::ErrorKind::OutOfMemory).into());
        }
        (said != 0 && got == to.len())
            .then_some(())
            .ok_or(Fault::Damaged)
    }
}

impl Drop for Decompressor {
    fn drop(&mut self) {
        // SAFETY: made by `new`.
        unsafe { CloseDecompressor(self.0) };
    }
}

fn compress(part: &[u8]) -> io::Result<Vec<u8>> {
    let mut out = vec![0; part.len() + part.len() / 8 + 4096];
    let block = BLOCK as u32;
    let (mut handle, mut got) = (null_mut(), 0);
    // SAFETY: every buffer with its true length, the handle closed once.
    unsafe {
        if CreateCompressor(COMPRESS_ALGORITHM_LZMS, null(), &mut handle) == 0 {
            return Err(io::Error::last_os_error());
        }
        let class = COMPRESS_INFORMATION_CLASS_BLOCK_SIZE;
        let done = SetCompressorInformation(handle, class, (&raw const block).cast(), 4) != 0
            && Compress(
                handle,
                part.as_ptr().cast(),
                part.len(),
                out.as_mut_ptr().cast(),
                out.len(),
                &mut got,
            ) != 0;
        let error = io::Error::last_os_error();
        CloseCompressor(handle);
        if !done {
            return Err(error);
        }
    }
    out.truncate(got);
    Ok(out)
}

/// The bytes of the resource.
pub(crate) fn bundle(program: &[u8], version: &str) -> io::Result<Vec<u8>> {
    if program.is_empty() || program.len() as u64 > LARGEST || !is_version(version) {
        let what = "an empty or too large program, or a version that is none";
        return Err(io::Error::new(io::ErrorKind::InvalidInput, what));
    }
    let parts: Vec<&[u8]> = program.chunks(BLOCK).collect();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    let mut packed = Vec::new();
    for group in parts.chunks(threads) {
        std::thread::scope(|s| {
            let running: Vec<_> = group
                .iter()
                .map(|part| s.spawn(|| compress(part)))
                .collect();
            for thread in running {
                packed.push(thread.join().expect("the packing thread ends"));
            }
        });
    }
    let mut data = MAGIC.to_vec();
    data.extend((program.len() as u64).to_le_bytes());
    data.extend(Sha256::digest(program));
    data.push(version.len() as u8);
    data.extend(version.as_bytes());
    for block in packed {
        let block = block?;
        data.extend((block.len() as u32).to_le_bytes());
        data.extend(block);
    }
    Ok(data)
}

/// For the packaging: `unpacker` with `program` inside, as `setup`.
pub fn pack(unpacker: &Path, program: &Path, version: &str, setup: &Path) -> io::Result<()> {
    let data = bundle(&fs::read(program)?, version)?;
    let size =
        u32::try_from(data.len()).map_err(|_| io::Error::from(io::ErrorKind::FileTooLarge))?;
    fs::copy(unpacker, setup)?;
    let file: Vec<u16> = setup.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: the names end with NUL, the data with its true length; an update that was begun is ended.
    let written = unsafe {
        let update = BeginUpdateResourceW(file.as_ptr(), 0);
        if update.is_null() {
            Err(io::Error::last_os_error())
        } else {
            let (kind, name) = (wide(TYPE), wide(NAME));
            let added = UpdateResourceW(
                update,
                kind.as_ptr(),
                name.as_ptr(),
                0,
                data.as_ptr().cast(),
                size,
            ) != 0;
            let error = io::Error::last_os_error();
            match EndUpdateResourceW(update, i32::from(!added)) {
                0 => Err(io::Error::last_os_error()),
                _ if !added => Err(error),
                _ => Ok(()),
            }
        }
    };
    if written.is_err() {
        let _ = fs::remove_file(setup);
    }
    written
}
