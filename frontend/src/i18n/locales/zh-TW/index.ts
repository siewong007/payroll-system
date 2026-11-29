import type { Messages } from '../en';

import { zhTWCommon } from './common';
import { zhTWAuth } from './auth';
import { zhTWEmployees } from './employees';
import { zhTWAttendance } from './attendance';
import { zhTWPayroll } from './payroll';
import { zhTWApprovals } from './approvals';
import { zhTWAdmin } from './admin';
import { zhTWMerit } from './merit';
import { zhTWServerErrors } from './serverErrors';

const zhTW: Messages = {
  ...zhTWCommon,
  ...zhTWAuth,
  ...zhTWEmployees,
  ...zhTWAttendance,
  ...zhTWPayroll,
  ...zhTWApprovals,
  ...zhTWAdmin,
  ...zhTWMerit,
  ...zhTWServerErrors,
};

export default zhTW;
