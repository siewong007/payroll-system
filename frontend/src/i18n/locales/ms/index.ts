import type { Messages } from '../en';

import { help } from './help';
import { msCommon } from './common';
import { msAuth } from './auth';
import { msEmployees } from './employees';
import { msAttendance } from './attendance';
import { msPayroll } from './payroll';
import { msApprovals } from './approvals';
import { msAdmin } from './admin';
import { msMerit } from './merit';
import { msServerErrors } from './serverErrors';

const ms: Messages = {
  help,
  ...msCommon,
  ...msAuth,
  ...msEmployees,
  ...msAttendance,
  ...msPayroll,
  ...msApprovals,
  ...msAdmin,
  ...msMerit,
  ...msServerErrors,
};

export default ms;
