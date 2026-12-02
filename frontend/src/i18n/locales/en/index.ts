/**
 * English (source-of-truth shape). The `Messages` type derived from this
 * object is what the other three locales are checked against — a missing or
 * extra key is a compile error there, and `src/tests/I18n.test.ts` re-checks
 * at runtime along with empty values, interpolation parity, and script purity.
 *
 * Key rules:
 * - Semantic nested keys; never locale-suffixed (`foo.en` is forbidden).
 * - Shared actions/states live in `common`; feature groups mirror pages/.
 * - Interpolation uses `{{var}}`; plurals use i18next `_one`/`_other`.
 */
import { help } from './help';
import { enCommon } from './common';
import { enAuth } from './auth';
import { enEmployees } from './employees';
import { enAttendance } from './attendance';
import { enPayroll } from './payroll';
import { enApprovals } from './approvals';
import { enAdmin } from './admin';
import { enMerit } from './merit';
import { enServerErrors } from './serverErrors';

const en = {
  help,
  ...enCommon,
  ...enAuth,
  ...enEmployees,
  ...enAttendance,
  ...enPayroll,
  ...enApprovals,
  ...enAdmin,
  ...enMerit,
  ...enServerErrors,
};

export default en;
export type Messages = typeof en;
