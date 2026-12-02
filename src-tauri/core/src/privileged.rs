//! Regras do helper quando roda como root (Linux, via `pkexec`).
//!
//! A GUI não é a única que pode chamar o helper: a autorização do Polkit
//! fica em cache por alguns minutos (`auth_admin_keep`), e nesse intervalo
//! QUALQUER processo do mesmo usuário consegue executar
//! `pkexec cloneforge-helper run` e mandar um job arbitrário pelo stdin.
//! Nada do que chega no job é confiável. Antes desta trava, um job
//! "clonagem arquivo → arquivo" executado como root lia ou gravava qualquer
//! arquivo do sistema (`/etc/shadow`, `/etc/sudoers.d/…`) — elevação de
//! privilégio completa.
//!
//! Com euid 0:
//! 1. **Dispositivos**: origem e destino de clonagem, origem de imagem e
//!    destino de restauração têm de ser discos/partições presentes na
//!    enumeração feita AQUI (as funções `plan_*` já garantem isso para tudo
//!    que é dispositivo). Arquivos comuns nessas posições são recusados.
//! 2. **Arquivos de imagem** (entrada do restore, saída da criação) são
//!    abertos, criados, renomeados e apagados com a identidade de quem chamou
//!    o `pkexec` (`PKEXEC_UID`): o helper nunca lê nem grava um arquivo que o
//!    próprio usuário não pudesse ler ou gravar.
//!
//! Sem privilégio (CI, testes file→file) o processo só alcança o que o
//! próprio usuário já alcança, então nada disso se aplica.

use std::ffi::OsString;

use crate::clone::ClonePlan;
use crate::image::{ImagePlan, RestorePlan};
use crate::io::{FileAccess, PathKind};

const ONLY_DEVICES: &str = "BLOQUEADO: como root, o helper só lê e grava discos e partições da enumeração — arquivos comuns não são aceitos nessa posição";

#[cfg(unix)]
pub fn is_privileged() -> bool {
    // SAFETY: geteuid não falha nem tem pré-condições.
    unsafe { libc::geteuid() == 0 }
}

#[cfg(not(unix))]
pub fn is_privileged() -> bool {
    // Fora do Unix o helper é só ferramenta de teste: ninguém o eleva.
    false
}

/// Clonagem privilegiada: os dois lados têm de ser dispositivos.
pub fn check_clone(plan: &ClonePlan) -> Result<(), String> {
    if plan.source.kind != PathKind::Device || plan.target.kind != PathKind::Device {
        return Err(ONLY_DEVICES.into());
    }
    Ok(())
}

/// Criação de imagem privilegiada: a origem tem de ser um dispositivo (o
/// helper não lê arquivos arbitrários como root). A saída é tratada por
/// `caller_access`.
pub fn check_create(plan: &ImagePlan) -> Result<(), String> {
    if plan.source.kind != PathKind::Device {
        return Err(ONLY_DEVICES.into());
    }
    Ok(())
}

/// Restauração privilegiada: o destino tem de ser um dispositivo.
pub fn check_restore(plan: &RestorePlan) -> Result<(), String> {
    if plan.target.kind != PathKind::Device {
        return Err(ONLY_DEVICES.into());
    }
    Ok(())
}

/// Como os arquivos de imagem devem ser acessados neste processo.
pub fn caller_access() -> Result<FileAccess, String> {
    Ok(match caller_uid_from(|k| std::env::var_os(k))? {
        Some(uid) => FileAccess::AsUser(uid),
        None => FileAccess::Direct,
    })
}

/// UID de quem invocou o helper. O `pkexec` zera o ambiente e define
/// `PKEXEC_UID` ele mesmo, então o valor não é controlado por quem chama.
/// `None` = root chamou diretamente: não há identidade menor para assumir.
pub(crate) fn caller_uid_from(
    get: impl Fn(&str) -> Option<OsString>,
) -> Result<Option<u32>, String> {
    for var in ["PKEXEC_UID", "SUDO_UID"] {
        let Some(raw) = get(var) else {
            continue;
        };
        // Presente mas ilegível é erro, nunca "sem identidade".
        let uid: u32 = raw
            .to_str()
            .and_then(|v| v.trim().parse().ok())
            .ok_or_else(|| format!("BLOQUEADO: {var} inválido"))?;
        return Ok((uid != 0).then_some(uid));
    }
    Ok(None)
}

/// Executa `f` com uid/gid efetivos e grupos suplementares de `uid` e depois
/// retoma os anteriores. FAIL-CLOSED: se a troca falhar, `f` não roda.
///
/// A troca vale para o processo inteiro (a glibc a propaga para todas as
/// threads); o helper só a usa em operações curtas de abrir/renomear/apagar
/// arquivo, sem outro I/O de arquivo em paralelo.
#[cfg(unix)]
#[allow(clippy::unnecessary_cast)] // os tipos da libc variam entre Linux e macOS
pub(crate) fn as_user<T>(uid: u32, f: impl FnOnce() -> T) -> Result<T, String> {
    let os_err = |what: &str| format!("BLOQUEADO: {what}: {}", std::io::Error::last_os_error());

    // SAFETY: chamadas diretas da libc sobre buffers locais, com os tamanhos
    // passados corretamente; `pwd.pw_name` aponta para `buf`, vivo até o fim.
    unsafe {
        let mut pwd: libc::passwd = std::mem::zeroed();
        let mut buf: Vec<libc::c_char> = vec![0; 16 * 1024];
        let mut found: *mut libc::passwd = std::ptr::null_mut();
        let rc = libc::getpwuid_r(uid, &mut pwd, buf.as_mut_ptr(), buf.len(), &mut found);
        if rc != 0 || found.is_null() {
            return Err(format!("BLOQUEADO: usuário de uid {uid} não encontrado"));
        }
        let gid = pwd.pw_gid;

        let count = libc::getgroups(0, std::ptr::null_mut());
        if count < 0 {
            return Err(os_err("getgroups"));
        }
        let mut saved_groups: Vec<libc::gid_t> = vec![0; count as usize];
        if count > 0 {
            let got = libc::getgroups(count, saved_groups.as_mut_ptr());
            if got < 0 {
                return Err(os_err("getgroups"));
            }
            saved_groups.truncate(got as usize);
        }
        let saved_egid = libc::getegid();
        let saved_euid = libc::geteuid();

        if libc::initgroups(pwd.pw_name, gid as _) != 0 {
            return Err(os_err("initgroups"));
        }
        if libc::setegid(gid) != 0 {
            let e = os_err("setegid");
            libc::setgroups(saved_groups.len() as _, saved_groups.as_ptr());
            return Err(e);
        }
        if libc::seteuid(uid) != 0 {
            let e = os_err("seteuid");
            libc::setegid(saved_egid);
            libc::setgroups(saved_groups.len() as _, saved_groups.as_ptr());
            return Err(e);
        }

        let out = f();

        let restored = libc::seteuid(saved_euid) == 0
            && libc::setegid(saved_egid) == 0
            && libc::setgroups(saved_groups.len() as _, saved_groups.as_ptr()) == 0;
        if !restored {
            return Err(os_err("não foi possível retomar o privilégio após acessar o arquivo"));
        }
        Ok(out)
    }
}

#[cfg(not(unix))]
pub(crate) fn as_user<T>(_uid: u32, _f: impl FnOnce() -> T) -> Result<T, String> {
    Err("BLOQUEADO: troca de identidade não é suportada neste sistema".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clone::{plan_clone_with, CloneRequest};
    use crate::clone::tests::TempDir;
    use crate::image::{plan_create_with, plan_restore_with, ImageRequest, RestoreRequest};
    use crate::safety::tests::disk;

    /// A troca de identidade vale para o processo INTEIRO. Como os testes
    /// rodam em threads paralelas, os que trocam a identidade e os que
    /// acessam arquivos como root não podem se sobrepor. (O helper real roda
    /// um job por vez.)
    static IDENTITY_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn identity_lock() -> std::sync::MutexGuard<'static, ()> {
        IDENTITY_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
        let pairs: Vec<(String, String)> =
            pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        move |k| pairs.iter().find(|(kk, _)| kk == k).map(|(_, v)| OsString::from(v))
    }

    #[test]
    fn identidade_de_quem_chamou() {
        assert_eq!(caller_uid_from(env(&[("PKEXEC_UID", "1000")])).unwrap(), Some(1000));
        assert_eq!(caller_uid_from(env(&[("SUDO_UID", " 1001 ")])).unwrap(), Some(1001));
        // PKEXEC_UID tem precedência sobre SUDO_UID
        assert_eq!(caller_uid_from(env(&[("SUDO_UID", "5"), ("PKEXEC_UID", "7")])).unwrap(), Some(7));
        // root chamando diretamente: não há identidade menor
        assert_eq!(caller_uid_from(env(&[("PKEXEC_UID", "0")])).unwrap(), None);
        assert_eq!(caller_uid_from(env(&[])).unwrap(), None);
        // valor ilegível é erro, nunca "sem identidade"
        for bad in ["", "abc", "-1", "1000; rm -rf /", "99999999999"] {
            assert!(caller_uid_from(env(&[("PKEXEC_UID", bad)])).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn arquivos_comuns_sao_recusados_como_root() {
        let _lock = identity_lock();
        let dir = TempDir::new("privileged");
        std::fs::write(dir.path("a.bin"), b"dados").unwrap();
        let (id, dev) = if cfg!(windows) {
            ("PhysicalDrive7", r"\\.\PhysicalDrive7")
        } else {
            ("sdzz", "/dev/sdzz")
        };
        let disks = vec![disk(id, dev, 1 << 30, false)];

        // clone arquivo → arquivo (o vetor de elevação de privilégio)
        let req = |src: &str, dst: &str| CloneRequest {
            source: src.into(),
            target: dst.into(),
            source_size: 0,
            block_size: None,
            verify: true,
        };
        let file_to_file = plan_clone_with(&req(&dir.path("a.bin"), &dir.path("b.bin")), &[]).unwrap();
        assert_eq!(check_clone(&file_to_file).unwrap_err(), ONLY_DEVICES);
        let file_to_disk = plan_clone_with(&req(&dir.path("a.bin"), dev), &disks).unwrap();
        assert!(check_clone(&file_to_disk).is_err(), "ler arquivo como root");

        // imagem com origem em arquivo
        let img = ImageRequest {
            source: dir.path("a.bin"),
            source_size: 0,
            output: dir.path("x.cfimg"),
            level: None,
            smart: false,
            fs: None,
            live: None,
        };
        let plan = plan_create_with(&img, &[], None).unwrap();
        assert!(check_create(&plan).is_err());

        // restore para arquivo
        let out = crate::image::run_create(&plan, &std::sync::atomic::AtomicBool::new(false), &|_| {}).unwrap();
        let rreq = RestoreRequest { image: out.output, target: dir.path("volta.bin"), verify: true };
        let rplan = plan_restore_with(&rreq, &[], FileAccess::Direct).unwrap();
        assert!(check_restore(&rplan).is_err());

        // restore para disco enumerado: permitido
        let rreq = RestoreRequest { target: dev.into(), ..rreq };
        let rplan = plan_restore_with(&rreq, &disks, FileAccess::Direct).unwrap();
        assert!(check_restore(&rplan).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn troca_de_identidade_que_falha_nao_executa_a_acao() {
        // Sem root não dá para trocar de identidade: tem de falhar FECHADO.
        let _lock = identity_lock();
        if is_privileged() {
            return;
        }
        let uid = unsafe { libc::getuid() };
        let mut rodou = false;
        let res = as_user(uid, || rodou = true);
        assert!(res.unwrap_err().starts_with("BLOQUEADO"));
        assert!(!rodou, "a ação rodou mesmo sem a troca de identidade");
    }

    /// Só roda como root (o CI executa este teste com `sudo`): confere que,
    /// com a identidade de um usuário comum, um arquivo só de root não abre,
    /// um arquivo criado pertence ao usuário com permissão 0600, e que o
    /// privilégio é retomado depois.
    #[cfg(unix)]
    #[test]
    fn como_root_arquivos_sao_acessados_com_a_identidade_do_usuario() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let _lock = identity_lock();
        if !is_privileged() {
            eprintln!("ignorado: requer root (o CI roda com sudo)");
            return;
        }
        let nobody = 65534u32;
        let base = std::env::temp_dir().join(format!("cloneforge-root-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("aberto")).unwrap();
        std::fs::set_permissions(base.join("aberto"), std::fs::Permissions::from_mode(0o777)).unwrap();
        let secreto = base.join("segredo.txt");
        std::fs::write(&secreto, b"so root le").unwrap();
        std::fs::set_permissions(&secreto, std::fs::Permissions::from_mode(0o600)).unwrap();
        let s = |p: &std::path::Path| p.to_string_lossy().into_owned();

        let access = FileAccess::AsUser(nobody);
        assert!(access.open_read("imagem", &s(&secreto)).is_err(), "nobody não pode ler arquivo só de root");

        let novo = base.join("aberto").join("img.cfimg.part");
        let f = access.create_private("saída", &s(&novo)).unwrap();
        drop(f);
        let meta = std::fs::metadata(&novo).unwrap();
        assert_eq!(meta.uid(), nobody, "arquivo criado pertence a quem chamou");
        assert_eq!(meta.mode() & 0o777, 0o600, "imagem não pode ser legível por outros usuários");
        access.rename(&s(&novo), &s(&base.join("aberto").join("img.cfimg"))).unwrap();

        // Gravar fora de onde o usuário pode gravar é recusado.
        assert!(access.create_private("saída", &s(&base.join("img.cfimg"))).is_err());

        // De volta a root.
        assert!(is_privileged());
        assert!(std::fs::read(&secreto).is_ok());
        let _ = std::fs::remove_dir_all(&base);
    }
}
