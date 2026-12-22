<?php

namespace Rhymix\Modules\Moonster_mearicut\Controllers;

use Rhymix\Modules\Moonster_mearicut\Models\License;

/**
 * 회원이 탈퇴하면 PC 이름·IP·메모가 남지 않게 함께 지운다
 */
class Events extends Base
{
	public function afterDeleteMember($obj)
	{
		$member_srl = (int)($obj->member_srl ?? 0);
		if ($member_srl > 0)
		{
			License::forget($member_srl);
		}
	}
}
