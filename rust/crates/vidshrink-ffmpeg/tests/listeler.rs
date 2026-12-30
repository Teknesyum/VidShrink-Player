use std::path::PathBuf;
use std::{env, fs};

use vidshrink_core::playlist::PlaylistEntry;
use vidshrink_ffmpeg::playlists::{
    NamedPlaylistError, NamedPlaylists, dropped_media, read, read_playable, write,
};

struct Klasor(PathBuf);

impl Klasor {
    fn yeni(ad: &str) -> Self {
        let yol = env::temp_dir().join(format!("vidshrink-liste-{ad}-{}", std::process::id()));
        fs::create_dir_all(&yol).unwrap();
        Self(yol)
    }

    fn dosya(&self, ad: &str) -> PathBuf {
        let yol = self.0.join(ad);
        fs::create_dir_all(yol.parent().unwrap()).unwrap();
        fs::write(&yol, b"x").unwrap();
        yol
    }

    fn girdi(&self, ad: &str) -> PlaylistEntry {
        PlaylistEntry::new(self.0.join(ad).to_string_lossy())
    }
}

impl Drop for Klasor {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn adlar(klasor: &std::path::Path) -> Vec<String> {
    let mut adlar: Vec<_> = fs::read_dir(klasor)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    adlar.sort();
    adlar
}

#[test]
fn yazilan_liste_geri_okunur() {
    let k = Klasor::yeni("yaz");
    k.dosya("alt/şarkı.mp4");
    let hedef = k.0.join("liste.m3u8");
    fs::write(&hedef, "eski").unwrap();
    let girdiler = [
        k.girdi("alt/şarkı.mp4"),
        k.girdi("yok.mp4"),
        PlaylistEntry::new("http://ornek.com/a.mp4"),
    ];
    write(&hedef, &girdiler).unwrap();
    let metin = fs::read_to_string(&hedef).unwrap();
    assert_eq!(
        metin,
        "#EXTM3U\n#EXTINF:-1,şarkı\nalt/şarkı.mp4\n#EXTINF:-1,yok\nyok.mp4\nhttp://ornek.com/a.mp4\n"
    );
    assert_eq!(read(&hedef, 1254).unwrap().len(), 3);
    let calinabilir = read_playable(&hedef, 1254).unwrap();
    assert_eq!(calinabilir.len(), 2);
    assert!(calinabilir[0].ends_with("şarkı.mp4"));
    assert_eq!(adlar(&k.0), ["alt", "liste.m3u8"]);
}

#[test]
fn yazilamayan_liste_gecici_dosya_birakmaz() {
    let k = Klasor::yeni("hata");
    let hedef = k.0.join("liste.m3u8");
    fs::create_dir_all(hedef.join("dolu")).unwrap();
    assert!(write(&hedef, &[k.girdi("a.mp4")]).is_err());
    assert_eq!(adlar(&k.0), ["liste.m3u8"]);
}

#[test]
fn adli_listeler() {
    let k = Klasor::yeni("adli");
    k.dosya("a.mp4");
    let l = NamedPlaylists::in_settings(&k.0, 1254);
    assert!(l.list().is_empty());
    let girdiler = [k.girdi("a.mp4"), k.girdi("yok.mp4")];
    assert_eq!(l.save("Akşam", &girdiler).unwrap(), "Akşam");
    assert_eq!(l.save("AKŞAM", &girdiler[..1]).unwrap(), "Akşam");
    assert_eq!(l.save("bahar", &girdiler).unwrap(), "bahar");
    assert!(matches!(l.save("x", &[]), Err(NamedPlaylistError::Empty)));
    assert!(matches!(
        l.save("..", &girdiler),
        Err(NamedPlaylistError::BadName)
    ));
    let ozet: Vec<_> = l
        .list()
        .into_iter()
        .map(|x| (x.name, x.count, x.missing))
        .collect();
    assert_eq!(ozet, [("Akşam".into(), 1, 0), ("bahar".into(), 2, 1)]);

    assert!(matches!(
        l.rename("bahar", "akşam"),
        Err(NamedPlaylistError::Taken)
    ));
    assert_eq!(l.rename("BAHAR", "Bahar").unwrap(), "Bahar");
    assert_eq!(adlar(l.folder()), ["Akşam.m3u8", "Bahar.m3u8"]);

    let disari = k.0.join("disari").join("Bahar.m3u");
    fs::create_dir_all(disari.parent().unwrap()).unwrap();
    l.export("bahar", &disari).unwrap();
    assert_eq!(read(&disari, 1254).unwrap().len(), 2);
    assert_eq!(l.import(&disari).unwrap(), "Bahar (2)");
    assert_eq!(l.import(&disari).unwrap(), "Bahar (3)");
    l.delete("bahar (2)").unwrap();
    assert!(matches!(
        l.delete("bahar (2)"),
        Err(NamedPlaylistError::NotFound)
    ));
    assert_eq!(
        adlar(l.folder()),
        ["Akşam.m3u8", "Bahar (3).m3u8", "Bahar.m3u8"]
    );
}

#[test]
fn birakilan_klasor_bir_duzey_taranir() {
    let k = Klasor::yeni("birak");
    for ad in [
        "b.mp4",
        "A.mkv",
        "c.mp3",
        "d.txt",
        ".e.mp4",
        ".f.mp3",
        "alt/g.mp4",
    ] {
        k.dosya(ad);
    }
    let bul = |ses| -> Vec<String> {
        dropped_media([k.0.clone(), k.0.join("b.mp4"), k.0.join("yok.mp4")], ses)
            .iter()
            .map(|y| y.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    };
    assert_eq!(bul(false), ["A.mkv", "b.mp4"]);
    assert_eq!(bul(true), ["A.mkv", "b.mp4", "c.mp3"]);
}
