/** The colors a track or a section can have, as a menu's row. */
import { MenuItem, SubMenu } from '@kition/base/editor'
import { useMusic } from '../music'
import { COLOURS } from '../song/colour'

export function ColourMenu({ now, set }: { now: string | null; set: (color: { rgb: string } | null) => void }) {
  const { t } = useMusic()
  return (
    <SubMenu path="color" label={t('color')}>
      <MenuItem label={t('color.none')} checked={!now} onSelect={() => set(null)} />
      {COLOURS.map((rgb) => (
        <MenuItem
          key={rgb}
          label={rgb}
          checked={now === rgb}
          icon={({ size = 14 }) => <span className="music-swatch" style={{ background: rgb, width: size, height: size }} aria-hidden="true" />}
          onSelect={() => set({ rgb })}
        />
      ))}
    </SubMenu>
  )
}
