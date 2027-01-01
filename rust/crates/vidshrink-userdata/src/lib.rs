pub mod archive;
mod disk;
pub mod history;
pub mod keymap;
pub mod ledger;
pub mod naming;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("kullanıcı verisi okunamadı ya da yazılamadı")]
    Io(#[from] std::io::Error),
    #[error("kullanıcı verisi biçimi geçersiz")]
    InvalidData,
    #[error("veri boyut sınırı aşıldı")]
    Limit,
    #[error("güvensiz dosya veya arşiv girdisi")]
    UnsafePath,
    #[error("önceki ayar geri yüklemesi tamamlanamadı, geri alma dosyaları korunuyor")]
    RecoveryRequired,
}
