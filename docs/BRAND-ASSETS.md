# Обработка логотипа · 0.2.0

Верхний логотип использует `public/brand/mark.png` с прозрачным alpha-каналом. Это извлечение существующей бабочки из `public/brand/avatar.png`, выполненное встроенным **imagegen**; новый знак не придумывался. Угловые пиксели прозрачны, фон удалён также вокруг усиков и между крыльями. Исходные `avatar.png` и `butterfly.png` сохранены.

Промпт обработки:

> Edit target: the supplied existing AQQUMA VPN graphite butterfly logo. Perform ONLY clean background extraction. Preserve the exact existing butterfly silhouette, four wings, antennae, graphite materials, mint/turquoise highlights, all internal holes and wing shapes, with no redesign, no added marks, no text. Remove the entire mint square background AND background visible through holes between/within the wings, leaving genuine transparent alpha. No glow or shadow extending outside the butterfly. Center this exact isolated existing butterfly with small transparent padding, square canvas, high resolution. This is a faithful logo cutout, not a new logo.

Для панели задач/трея используется отдельный `public/brand/app-icon.svg`: та же бабочка помещена на графитовую поверхность с округлёнными углами и прозрачностью за её пределами. По нему Tauri CLI создал PNG разных размеров и ICO с несколькими разрешениями. Исходный знак внутри не менялся. Чтобы пересоздать системные иконки:

```powershell
npx tauri icon public/brand/app-icon.svg
```

Цвет выбранного акцента применяется к активной навигации, второй строке главного заголовка, точечной бабочке фона, выбранным серверу/пресету, маркеру глобуса, переключателям и единственной общей кнопке подключения. Исходная бабочка не перекрашивается настройками темы.
