//! Private system-resource forwarding for the standalone macOS CLI.
//!
//! The executable retains three CBLAS entry points without loading Accelerate
//! during startup. Their first use acquires the system framework and preserves
//! its handle for the process lifetime. Every call then forwards its arguments
//! unchanged to that framework. No numerical operations or results live here.

#[cfg(target_os = "macos")]
mod native {
    use std::cell::Cell;
    use std::ffi::{CStr, c_double, c_int, c_void};
    use std::sync::OnceLock;

    // Legacy LP64 ABI from the system Accelerate/vecLib public cblas.h:
    // CBLAS_ORDER and CBLAS_TRANSPOSE are C enums; all dimensions are C int.
    type Ddot =
        unsafe extern "C" fn(c_int, *const c_double, c_int, *const c_double, c_int) -> c_double;
    type Dgemv = unsafe extern "C" fn(
        c_int,
        c_int,
        c_int,
        c_int,
        c_double,
        *const c_double,
        c_int,
        *const c_double,
        c_int,
        c_double,
        *mut c_double,
        c_int,
    );
    type Dgemm = unsafe extern "C" fn(
        c_int,
        c_int,
        c_int,
        c_int,
        c_int,
        c_int,
        c_double,
        *const c_double,
        c_int,
        *const c_double,
        c_int,
        c_double,
        *mut c_double,
        c_int,
    );

    struct Functions {
        ddot: Ddot,
        dgemv: Dgemv,
        dgemm: Dgemm,
        // Store the immutable handle as an address. It is never closed or used
        // after initialization, so function pointers remain valid in all threads.
        _handle: usize,
    }

    static FUNCTIONS: OnceLock<Functions> = OnceLock::new();
    thread_local! {
        static ACQUIRING: Cell<bool> = const { Cell::new(false) };
    }

    fn functions() -> &'static Functions {
        // A framework constructor must not reenter the same initializer and
        // deadlock. Other threads wait for the single immutable publication.
        if ACQUIRING.get() {
            acquisition_failed(b"reentrant framework acquisition");
        }
        FUNCTIONS.get_or_init(|| {
            ACQUIRING.set(true);
            let functions =
                acquire(c"/System/Library/Frameworks/Accelerate.framework/Versions/A/Accelerate");
            ACQUIRING.set(false);
            functions
        })
    }

    fn acquire(path: &CStr) -> Functions {
        // SAFETY: path is a live NUL-terminated string. The absolute framework
        // name and RTLD_FIRST prohibit lookup through the executable's symbols.
        let handle = unsafe {
            libc::dlopen(
                path.as_ptr(),
                libc::RTLD_NOW | libc::RTLD_LOCAL | libc::RTLD_FIRST,
            )
        };
        if handle.is_null() {
            acquisition_failed(b"cannot open the system Accelerate framework");
        }
        let ddot = resolve(handle, c"cblas_ddot");
        let dgemv = resolve(handle, c"cblas_dgemv");
        let dgemm = resolve(handle, c"cblas_dgemm");
        Functions {
            // SAFETY: each validated address names the corresponding public C
            // function with the exact legacy LP64 prototype declared above.
            ddot: unsafe { std::mem::transmute::<*mut c_void, Ddot>(ddot) },
            // SAFETY: as above, for cblas_dgemv.
            dgemv: unsafe { std::mem::transmute::<*mut c_void, Dgemv>(dgemv) },
            // SAFETY: as above, for cblas_dgemm.
            dgemm: unsafe { std::mem::transmute::<*mut c_void, Dgemm>(dgemm) },
            _handle: handle as usize,
        }
    }

    fn resolve(handle: *mut c_void, name: &CStr) -> *mut c_void {
        // SAFETY: handle was returned by dlopen and remains open forever; name
        // is live and NUL-terminated. No global-scope symbol lookup is used.
        let address = unsafe { libc::dlsym(handle, name.as_ptr()) };
        if address.is_null() {
            acquisition_failed(b"missing system CBLAS entry point");
        }
        let local = [
            cblas_ddot as *const (),
            cblas_dgemv as *const (),
            cblas_dgemm as *const (),
        ];
        if local
            .iter()
            .any(|&entry| entry.cast_mut().cast::<c_void>() == address)
        {
            acquisition_failed(b"system CBLAS lookup resolved to a forwarding entry point");
        }
        let mut owner = std::mem::MaybeUninit::<libc::Dl_info>::uninit();
        // SAFETY: address is a non-null symbol address, owner has writable space
        // for Dl_info, and dladdr initializes it on success.
        if unsafe { libc::dladdr(address.cast_const(), owner.as_mut_ptr()) } == 0 {
            acquisition_failed(b"cannot identify the system CBLAS provider");
        }
        // SAFETY: the successful dladdr call initialized this value.
        let owner = unsafe { owner.assume_init() };
        if owner.dli_fname.is_null() {
            acquisition_failed(b"system CBLAS provider has no image name");
        }
        // SAFETY: dladdr supplies a NUL-terminated image name whose image remains
        // loaded through the retained framework handle.
        let image = unsafe { CStr::from_ptr(owner.dli_fname) };
        if !image
            .to_bytes()
            .starts_with(b"/System/Library/Frameworks/Accelerate.framework/")
        {
            acquisition_failed(b"CBLAS entry point is outside the system Accelerate framework");
        }
        address
    }

    fn acquisition_failed(reason: &[u8]) -> ! {
        const PREFIX: &[u8] = b"kerykeion: unsupported native resource: ";
        // SAFETY: the byte slices remain live for each write, and abort never
        // returns or unwinds across a C ABI boundary. No numeric result is made.
        unsafe {
            libc::write(libc::STDERR_FILENO, PREFIX.as_ptr().cast(), PREFIX.len());
            libc::write(libc::STDERR_FILENO, reason.as_ptr().cast(), reason.len());
            libc::write(libc::STDERR_FILENO, b"\n".as_ptr().cast(), 1);
            libc::abort();
        }
    }

    // These private Rust functions export precisely the three existing C ABI
    // symbols consumed by the optional backend. The caller retains the public
    // CBLAS buffer, stride and dimension safety obligations.
    #[unsafe(no_mangle)]
    unsafe extern "C" fn cblas_ddot(
        n: c_int,
        x: *const c_double,
        incx: c_int,
        y: *const c_double,
        incy: c_int,
    ) -> c_double {
        // SAFETY: forward the caller's exact CBLAS contract and all arguments to
        // the validated system function; no buffers are read by this adapter.
        unsafe { (functions().ddot)(n, x, incx, y, incy) }
    }

    #[unsafe(no_mangle)]
    unsafe extern "C" fn cblas_dgemv(
        order: c_int,
        trans: c_int,
        m: c_int,
        n: c_int,
        alpha: c_double,
        a: *const c_double,
        lda: c_int,
        x: *const c_double,
        incx: c_int,
        beta: c_double,
        y: *mut c_double,
        incy: c_int,
    ) {
        // SAFETY: as for ddot; argument order, pointers and scalar bits are kept.
        unsafe { (functions().dgemv)(order, trans, m, n, alpha, a, lda, x, incx, beta, y, incy) }
    }

    #[unsafe(no_mangle)]
    unsafe extern "C" fn cblas_dgemm(
        order: c_int,
        transa: c_int,
        transb: c_int,
        m: c_int,
        n: c_int,
        k: c_int,
        alpha: c_double,
        a: *const c_double,
        lda: c_int,
        b: *const c_double,
        ldb: c_int,
        beta: c_double,
        c: *mut c_double,
        ldc: c_int,
    ) {
        // SAFETY: as for ddot; argument order, pointers and scalar bits are kept.
        unsafe {
            (functions().dgemm)(
                order, transa, transb, m, n, k, alpha, a, lda, b, ldb, beta, c, ldc,
            )
        }
    }

    struct EntryPoints {
        ddot: Ddot,
        dgemv: Dgemv,
        dgemm: Dgemm,
    }

    #[used]
    static ENTRY_POINTS: EntryPoints = EntryPoints {
        ddot: cblas_ddot,
        dgemv: cblas_dgemv,
        dgemm: cblas_dgemm,
    };

    pub(super) fn retain() {
        // An observable reference keeps the three definitions available through
        // whole-program LTO without acquiring any optional native resource.
        let entries = std::hint::black_box(&ENTRY_POINTS);
        std::hint::black_box((entries.ddot, entries.dgemv, entries.dgemm));
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::os::unix::process::ExitStatusExt;

        fn direct() -> Functions {
            acquire(c"/System/Library/Frameworks/Accelerate.framework/Versions/A/Accelerate")
        }

        fn same_bits(left: &[f64], right: &[f64]) {
            assert_eq!(left.len(), right.len());
            assert!(
                left.iter()
                    .zip(right)
                    .all(|(a, b)| a.to_bits() == b.to_bits())
            );
        }

        #[test]
        fn forwards_system_cblas_without_changing_arguments_or_results() {
            let system = direct();
            let x = [1.25, -2.5, 3.75, 4.5, -5.25, 6.0];
            let y = [-7.5, 8.25, 9.5, -10.75, 11.0, 12.5];
            for (n, incx, incy) in [(0, 1, 1), (3, 1, 1), (3, 2, -1), (3, -1, 2)] {
                // SAFETY: both arrays cover every element addressed by these
                // valid legacy CBLAS lengths and positive/negative increments.
                let (forwarded, expected) = unsafe {
                    (
                        cblas_ddot(n, x.as_ptr(), incx, y.as_ptr(), incy),
                        (system.ddot)(n, x.as_ptr(), incx, y.as_ptr(), incy),
                    )
                };
                assert!(
                    forwarded.to_bits() == expected.to_bits(),
                    "forwarded CBLAS scalar bits differ"
                );
            }

            let a = [1.25, -2.5, 3.75, 4.5, -5.25, 6.0];
            for (order, trans, lda, incx, incy) in [
                (101, 111, 3, 1, 1),
                (101, 112, 3, 2, -1),
                (102, 111, 2, -1, 2),
                (102, 112, 2, 1, 1),
            ] {
                let mut forwarded = [2.5, 3.75, -4.25, 5.5, 6.25, -7.0];
                let mut expected = forwarded;
                // SAFETY: a is 2x3 with the layout's prescribed leading
                // dimension; x and both y buffers cover the transposed shape
                // and all tested increments, including unused padding.
                unsafe {
                    cblas_dgemv(
                        order,
                        trans,
                        2,
                        3,
                        0.75,
                        a.as_ptr(),
                        lda,
                        x.as_ptr(),
                        incx,
                        -0.25,
                        forwarded.as_mut_ptr(),
                        incy,
                    );
                    (system.dgemv)(
                        order,
                        trans,
                        2,
                        3,
                        0.75,
                        a.as_ptr(),
                        lda,
                        x.as_ptr(),
                        incx,
                        -0.25,
                        expected.as_mut_ptr(),
                        incy,
                    );
                }
                same_bits(&forwarded, &expected);
            }

            let b = [-1.5, 2.25, 3.5, -4.75, 5.0, 6.25];
            for (order, transa, transb, lda, ldb) in [
                (101, 111, 111, 3, 2),
                (102, 112, 111, 3, 3),
                (101, 112, 112, 2, 3),
                (102, 111, 112, 2, 2),
            ] {
                let mut forwarded = [2.5, 3.75, -4.25, 5.5];
                let mut expected = forwarded;
                // SAFETY: each layout/transposition pair describes two six-
                // element matrices whose 2x2 product fits the four-element
                // output and the stated leading dimensions.
                unsafe {
                    cblas_dgemm(
                        order,
                        transa,
                        transb,
                        2,
                        2,
                        3,
                        0.75,
                        a.as_ptr(),
                        lda,
                        b.as_ptr(),
                        ldb,
                        -0.25,
                        forwarded.as_mut_ptr(),
                        2,
                    );
                    (system.dgemm)(
                        order,
                        transa,
                        transb,
                        2,
                        2,
                        3,
                        0.75,
                        a.as_ptr(),
                        lda,
                        b.as_ptr(),
                        ldb,
                        -0.25,
                        expected.as_mut_ptr(),
                        2,
                    );
                }
                same_bits(&forwarded, &expected);
            }

            // Direct handle lookup must identify the same native implementations
            // cached by forwarding, never one of the executable's three stubs.
            assert!(
                functions().ddot as usize == system.ddot as usize,
                "system dot address differs"
            );
            assert!(
                functions().dgemv as usize == system.dgemv as usize,
                "system gemv address differs"
            );
            assert!(
                functions().dgemm as usize == system.dgemm as usize,
                "system gemm address differs"
            );
        }

        #[test]
        fn concurrent_calls_share_immutable_native_entry_points() {
            let direct = direct();
            let barrier = std::sync::Barrier::new(8);
            std::thread::scope(|scope| {
                for _ in 0..8 {
                    let barrier = &barrier;
                    let direct = &direct;
                    scope.spawn(move || {
                        let x = [1.25, -2.5, 3.75];
                        let y = [-7.5, 8.25, 9.5];
                        barrier.wait();
                        // SAFETY: both three-element buffers meet the unit-
                        // stride CBLAS contract and remain live for both calls.
                        let (forwarded, expected) = unsafe {
                            (
                                cblas_ddot(3, x.as_ptr(), 1, y.as_ptr(), 1),
                                (direct.ddot)(3, x.as_ptr(), 1, y.as_ptr(), 1),
                            )
                        };
                        assert!(
                            forwarded.to_bits() == expected.to_bits(),
                            "concurrent forwarding bits differ"
                        );
                        assert!(
                            functions().ddot as usize == direct.ddot as usize,
                            "concurrent system dot address differs"
                        );
                    });
                }
            });
        }

        #[test]
        fn failed_resource_acquisition_aborts_with_clear_native_error() {
            const CHILD: &str = "KERYKEION_CLI_LOADER_TEST_ABORT_CHILD";
            if std::env::var_os(CHILD).is_some() {
                // The test-only path is deliberately missing. Production has
                // no environment override or fallback resource selection.
                acquire(c"/System/Library/Frameworks/KerykeionMissingTest.framework/Missing");
                panic!("the missing system resource unexpectedly opened");
            }
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "native::tests::failed_resource_acquisition_aborts_with_clear_native_error",
                    "--nocapture",
                ])
                .env(CHILD, "1")
                .output()
                .unwrap();
            assert_eq!(output.status.signal(), Some(libc::SIGABRT));
            assert!(output.stderr.windows(b"kerykeion: unsupported native resource: cannot open the system Accelerate framework\n".len()).any(|bytes| bytes == b"kerykeion: unsupported native resource: cannot open the system Accelerate framework\n"));
        }
    }
}

/// Retain the standalone executable's system-resource forwarding entry points.
///
/// This link anchor performs no resource acquisition or numerical operation.
/// On other platforms it has no effect.
pub fn retain() {
    #[cfg(target_os = "macos")]
    native::retain();
}
