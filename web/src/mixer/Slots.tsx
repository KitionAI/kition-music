/** What sound goes through on a strip: its effects in short, and what is sent to submixes. */
import { EllipsisVerticalIcon, PlusIcon, PowerIcon, TrashIcon } from '@kition/tessera/icons/react'
import { Button, IconButton, MenuButton, MenuItem, MenuSeparator } from '@kition/base/editor'
import { useMusic } from '../music'
import { ToggleRow } from '../view/ToggleRow'
import { trackOf, type Effect, type Send, type Track } from '../song/model'
import { AddEffect } from '../sound/EffectsPane'
import { showAutomation, showEffect } from '../sound/shown'
import { effectOf } from '../sound/sounds'
import { useDraft } from './draft'
import { LevelField } from './LevelField'
import { submixesFor } from './routes'

function Insert({ track, effect }: { track: Track; effect: Effect }) {
  const { sounds, run, view, readOnly, phrase, t } = useMusic()
  const sound = effectOf(sounds, effect.kind)
  const name = sound ? phrase(sound.name) : effect.kind
  const { shown: on, latest, put } = useDraft(`${effect.id} enabled`, effect.enabled, (enabled) => run('effect.set', { id: effect.id, enabled }))
  return (
    <div className="music-slot" data-off={!on || undefined} data-testid="music-strip-insert" data-effect={effect.id}>
      <IconButton
        icon={PowerIcon}
        size="4xs"
        label={t('sound.effectOn', { name })}
        pressed={on}
        disabled={readOnly}
        onClick={() => put(!latest())}
        data-testid="music-strip-insert-on"
      />
      <button type="button" className="music-slot-name" title={name} onClick={() => showEffect(view, track.id, effect.id)} data-testid="music-strip-insert-open">
        {name}
      </button>
    </div>
  )
}

function SendRow({ track, send }: { track: Track; send: Send }) {
  const { song, run, view, readOnly, t } = useMusic()
  const { shown, preview, put } = useDraft(`${send.id} level`, send.level, (level) => run('send.set', { id: send.id, level }))
  const name = trackOf(song, send.submix)?.name ?? t('mixer.nowhere')
  const automated = send.automations.length > 0
  return (
    <div className="music-send" data-testid="music-strip-send" data-send={send.id} data-pre={send.preFader || undefined}>
      <LevelField label={name} named value={shown} {...(automated ? { says: t('sound.auto') } : {})} onChange={(value, final) => (final ? put(value) : preview(value))} width="100%" testId="music-strip-send-level" />
      <MenuButton
        align="end"
        portal
        menuTestId="music-send-menu"
        label={t('mixer.sendMenu', { name })}
        trigger={({ toggle }) => <IconButton icon={EllipsisVerticalIcon} size="5xs" iconSize={12} label={t('mixer.sendMenu', { name })} onClick={toggle} data-testid="music-strip-send-more" />}
      >
        <ToggleRow field="preFader" of={[{ id: send.id, on: send.preFader }]} label={t('mixer.preFader')} description={t('mixer.preFaderHelp')} disabled={readOnly} onToggle={(preFader) => run('send.set', { id: send.id, preFader })} testId="music-send-pre" />
        <MenuItem label={t(automated ? 'sound.showAutomation' : 'sound.automate')} onSelect={() => showAutomation(view, track.id, send.id, 'level')} />
        <MenuSeparator />
        <MenuItem icon={TrashIcon} label={t('mixer.removeSend')} tone="danger-hover" disabled={readOnly} onSelect={() => void run('edit.delete', { ids: [send.id] })} testId="music-send-remove" />
      </MenuButton>
    </div>
  )
}

/** Sends the track to a submix as well; one it is sent to already is not offered again. */
function AddSend({ track }: { track: Track }) {
  const { song, run, t } = useMusic()
  const open = submixesFor(song, track).filter((submix) => !track.sends.some((send) => send.submix === submix.id))
  return (
    <MenuButton
      align="end"
      portal
      menuTestId="music-add-send-menu"
      label={t('mixer.addSend')}
      emptyText={t('mixer.noSubmix')}
      trigger={({ toggle }) => (
        <Button variant="ghost" size="3xs" iconOnly aria-label={t('mixer.addSend')} title={t('mixer.addSend')} onClick={toggle} data-testid="music-strip-add-send">
          <PlusIcon size={12} aria-hidden="true" />
        </Button>
      )}
    >
      {open.map((submix) => (
        <MenuItem key={submix.id} label={submix.name} onSelect={() => void run('send.add', { track: track.id, submix: submix.id, level: -12 })} testId="music-add-send-to" data-track={submix.id} />
      ))}
    </MenuButton>
  )
}

export function Slots({ track }: { track: Track }) {
  const { readOnly, t } = useMusic()
  return (
    <div className="music-strip-slots">
      <div className="music-slots" role="group" aria-label={t('sound.effects')}>
        <div className="music-slots-head">
          <span>{t('sound.effects')}</span>
          <AddEffect track={track} quiet />
        </div>
        {track.effects.map((effect) => (
          <Insert key={effect.id} track={track} effect={effect} />
        ))}
      </div>
      {track.kind === 'master' ? null : (
        <div className="music-slots" role="group" aria-label={t('mixer.sends')}>
          <div className="music-slots-head">
            <span>{t('mixer.sends')}</span>
            {readOnly ? null : <AddSend track={track} />}
          </div>
          {track.sends.map((send) => (
            <SendRow key={send.id} track={track} send={send} />
          ))}
        </div>
      )}
    </div>
  )
}
