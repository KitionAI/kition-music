/** The parameters of an instrument or an effect as a form, made from the engine's table of them. */
import { useMemo } from 'react'
import { useMusic } from '../music'
import type { Automation } from '../song/model'
import { ParamField } from './ParamField'
import { groupsOf, isBank, shortName, type Group } from './params'
import type { Param } from './sounds'

type ParamFormProps = {
  /** The instrument or effect they are of. */
  owner: string
  params: readonly Param[]
  /** What is set; the others are at the sound's default. */
  values: Readonly<Record<string, number>>
  /** What the preset has them at. */
  own: Readonly<Record<string, number>>
  automations: readonly Automation[]
  onCommit: (param: string, value: number) => Promise<unknown>
  /** Whether a parameter can be automated; `mix` of an effect is the effect's own. */
  canAutomate: (param: string) => boolean
  onAutomation: (param: string) => void
}

export function ParamForm({ owner, params, values, own, automations, onCommit, canAutomate, onAutomation }: ParamFormProps) {
  const { phrase } = useMusic()
  const groups = useMemo(() => groupsOf(params), [params])
  const bank = isBank(groups)
  const field = (group: Group, param: Param, narrow: boolean) => {
    const id = param.param
    const rest = own[id] ?? param.default
    return (
      <ParamField
        key={id}
        field={`${owner} param ${id}`}
        param={param}
        name={phrase(shortName(group, param))}
        value={values[id] ?? param.default}
        own={rest}
        automated={automations.some((one) => one.param === id)}
        narrow={narrow}
        onCommit={(value) => onCommit(id, value)}
        {...(canAutomate(id) ? { onAutomation: () => onAutomation(id) } : {})}
      />
    )
  }
  return (
    <div className="music-params">
      {groups.map((group) => {
        const row = bank && group.name !== null
        return (
          <div key={group.params[0]!.param} className={row ? 'music-params-row' : 'music-params-group'} role="group" aria-label={group.name ? phrase(group.name) : undefined}>
            {group.name && group.params.length > 1 ? <span className="music-params-name">{phrase(group.name)}</span> : null}
            {group.params.map((param) => field(group, param, row))}
          </div>
        )
      })}
    </div>
  )
}
