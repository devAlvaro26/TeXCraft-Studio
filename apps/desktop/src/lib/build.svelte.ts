import { asFailure, desktop, type BuildReport, type Engine, type Failure } from './desktop'

interface Request {
  workspace: number
  main: number | null
  confirmed: boolean
  prepare: () => Promise<[number, number][] | null>
  failed: (failure: Failure) => void
}

export class Build {
  phase = $state<'idle' | 'saving' | 'checking' | 'compiling' | 'canceling'>('idle')
  busy = $derived(this.phase !== 'idle')
  engine = $state<Engine>('pdflatex')
  report: BuildReport | null = $state.raw(null)
  stale = $state(false)
  trusted = false
  private id: number | null = null
  private pending?: Promise<void>

  edited = () => {
    if (this.busy || this.report) this.stale = true
  }

  reset(keepTrust = false) {
    this.report = null
    this.stale = false
    this.trusted = keepTrust && this.trusted
    if (!keepTrust) this.engine = 'pdflatex'
  }

  start(request: Request) {
    if (this.busy) return
    this.pending = this.run(request)
  }

  private async run({ workspace, main, confirmed, prepare, failed }: Request) {
    let finished = false
    this.phase = 'saving'
    try {
      const revisions = await prepare()
      if (!revisions || this.canceling()) return
      this.phase = 'checking'
      this.stale = false
      this.report = await desktop.build(workspace, main, this.engine, revisions, confirmed, progress => {
        // A message queued on an earlier channel must never retarget Cancel.
        if (finished) return
        this.trusted = true
        this.id = progress.buildId
        if (this.canceling()) void this.sendCancel()
        else this.phase = progress.phase
      })
      this.trusted = true
    } catch (reason) {
      this.stale = true
      failed(asFailure(reason))
    } finally {
      finished = true
      this.id = null
      this.phase = 'idle'
    }
  }

  private canceling() { return this.phase === 'canceling' }

  private async sendCancel() {
    const id = this.id
    if (id === null) return
    try {
      await desktop.cancelBuild(id)
    } catch (reason) {
      // The final result can win the race with a cancellation request.
      if (asFailure(reason).code !== 'stale' && this.id === id) this.phase = 'compiling'
    }
  }

  async stop() {
    if (this.busy && !this.canceling()) {
      this.phase = 'canceling'
      await this.sendCancel()
    }
    await this.pending
  }
}
