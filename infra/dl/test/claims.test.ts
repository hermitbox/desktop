import { expect, test } from 'bun:test'
import { mayWrite, WRITER } from '../src/index.ts'

const good = {
  repository: WRITER.repository,
  ref: WRITER.ref,
  event_name: 'push',
  job_workflow_ref: WRITER.workflow,
}

test('only the main Build workflow of hermitbox/desktop may publish', () => {
  expect(mayWrite(good)).toBe(true)
  expect(mayWrite({ ...good, ref: 'refs/heads/claude/x' })).toBe(false)
  expect(mayWrite({ ...good, repository: 'someone/desktop' })).toBe(false)
  expect(mayWrite({ ...good, event_name: 'pull_request' })).toBe(false)
  expect(
    mayWrite({
      ...good,
      job_workflow_ref:
        'hermitbox/desktop/.github/workflows/other.yml@refs/heads/main',
    }),
  ).toBe(false)
})
