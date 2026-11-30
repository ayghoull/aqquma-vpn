# Источники и лицензии

- sing-box **1.14.6**, GPL-3.0: https://github.com/SagerNet/sing-box/releases/tag/v1.14.6
- Исходники точной сборки, без наших изменений: https://github.com/SagerNet/sing-box/tree/a713aee3058f97f3facc98e85244a3e73c82dca1
- Архив исходников: https://github.com/SagerNet/sing-box/archive/a713aee3058f97f3facc98e85244a3e73c82dca1.tar.gz
- SHA-256 Windows-архива: `c298c9c295d320ac838aa284a36121cd6f1450feb6768b56fa4ed59f0d24517b`
- GeoIP / GeoSite: SagerNet/sing-geoip и SagerNet/sing-geosite, точные коммиты и хеши в `geodata-lock.json`.
- Карта: Natural Earth, общественное достояние, через https://github.com/topojson/world-atlas
- Шрифты Inter и JetBrains Mono: SIL Open Font License, включены в уведомления.
- Исходный логотип/аватар: материалы проекта AQQUMA VPN из предыдущего чата, комплект Mint-v2; не перерисованы. Права на бренд и эти изображения не включены в MIT-лицензию кода.

При публичном распространении ядра сохраните GPL-3.0, предоставьте соответствующие исходники именно этой версии с необходимыми файлами сборки либо соответствующее требованиям GPL предложение исходников. Наличие этой ссылки не заменяет всех обязанностей распространителя GPL. Клиент и ядро — отдельные процессы; ядро не изменено.

Технические первоисточники:
- https://v2.tauri.app/develop/sidecar/
- https://v2.tauri.app/learn/system-tray/
- https://v2.tauri.app/plugin/autostart/
- https://sing-box.sagernet.org/configuration/inbound/tun/
- https://sing-box.sagernet.org/configuration/route/
- https://sing-box.sagernet.org/configuration/rule-set/
- https://sing-box.sagernet.org/configuration/experimental/clash-api/
- https://rust-lang.org/tools/install/

Полный текст GPL v3 поставляется в GPL-3.0.txt. Архив точных исходников sing-box включён как sing-box-1.14.6-source.tar.gz; контрольная сумма записывается в пакет сборки.

## Добавления 0.5

Xray-core 26.11.9: https://github.com/XTLS/Xray-core/releases/tag/v26.11.9 . Версии и SHA-256 в xray-lock.json. MPL-2.0 в XRAY-LICENSE.txt, соответствующий исходный архив включён как xray-26.11.9-source.tar.gz. Ядра не изменены и работают отдельными процессами.

Геолокация устройства: стандартный Geolocation API; резервный сервис IP: https://ipwhois.io/documentation . Запрос передаёт сервису IP соединения, координаты устройства ему не отправляются.

Звуки синтезированы scripts/sounds.mjs, сторонние аудиозаписи не использованы.
