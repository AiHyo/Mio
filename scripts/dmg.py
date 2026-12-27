# dmgbuild 的设置，由 scripts/dmg.sh 使用
format = 'ULFO'
files = ['build/Mio.app']
symlinks = {'Applications': '/Applications'}
background = 'Resources/dmg/background.png'
window_rect = ((300, 300), (640, 448))
default_view = 'icon-view'
icon_size = 112
text_size = 13
icon_locations = {'Mio.app': (160, 185), 'Applications': (480, 185)}
