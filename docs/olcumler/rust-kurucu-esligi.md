# Rust Kurucusu Ve C# 0.0.3 Kurucusu

2026-12-29, Windows 11 (22631), yayındaki 0.0.3 paketi. İki kurucu da aynı boş klasöre ve aynı deneme kayıt köküne (`HKCU\Software\VidShrink-Deneme`) sırayla kurdu; gerçek kuruluma dokunulmadı.

| Karşılaştırılan | C# 0.0.3 | Rust | Fark |
| --- | ---: | ---: | --- |
| Kayıt satırı (`reg query /s`, sıralı) | 2559 | 2559 | yok |
| Kurulan dosya (sha256) | 664 | 664 | yok |
| Kısayol adları | 3 | 3 | yok |
| Günlük satırları | 10 | 10 | yok |
| Kurucu boyu | 11,8 MB | 1,8 MB | |
| Süre (tek koşum, ağ dahil) | 5,1 sn | 5,3 ve 7,3 sn | ağ oynaklığı, hız hükmü çıkmaz |

- C#'ın kurduğunu Rust kaldırdı; geriye kalan klasör ve kayıtlar Rust'ın kendi kurulumunu kaldırdığındakiyle aynı.
- Üstüne yeniden kurma geçti.
- Denenmeyen: varsayılan kayıt kökü, Windows 11 sağ tık paketi (`Add-AppxPackage`), temiz bir makine, `--add-to-path`, çevrimdışı arşiv. Kabuk paketi yolu yalnız sahte `Host` ile sınanabilir durumda.
