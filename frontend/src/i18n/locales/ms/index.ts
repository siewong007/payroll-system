import type { Messages } from '../en';

import { msCommon } from './common';
import { msAuth } from './auth';
import { msEmployees } from './employees';
import { msAttendance } from './attendance';
import { msPayroll } from './payroll';
import { msApprovals } from './approvals';
import { msAdmin } from './admin';
import { msServerErrors } from './serverErrors';

const ms: Messages = {
  ...msCommon,
  ...msAuth,
  ...msEmployees,
  ...msAttendance,
  ...msPayroll,
  ...msApprovals,
  ...msAdmin,
  ...msServerErrors,
};

export default ms;
