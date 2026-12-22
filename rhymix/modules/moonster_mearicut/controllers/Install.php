<?php

namespace Rhymix\Modules\Moonster_mearicut\Controllers;

use ModuleController;
use ModuleModel;
use Rhymix\Modules\Moonster_mearicut\Models\Sign;

/**
 * 설치: 회원이 들어올 페이지(/mearicut)를 자동으로 만들고, 사용 허가에 서명할 키를 만든다. 테이블은 schemas 로 코어가 만든다
 */
class Install extends Base
{
	const MID = 'mearicut';

	public function moduleInstall()
	{
		$output = self::_createPage();
		return $output->toBool() ? Sign::createKey() : $output;
	}

	public function checkUpdate()
	{
		return (!self::_hasPage() && !ModuleModel::isIDExists(self::MID)) || !Sign::hasKey();
	}

	public function moduleUpdate()
	{
		$output = self::_createPage();
		return $output->toBool() ? Sign::createKey() : $output;
	}

	public function recompileCache()
	{
	}

	private static function _hasPage(): bool
	{
		return count(ModuleModel::getModuleSrlByMid(self::MID) ?: []) > 0
			|| count(ModuleModel::getMidList((object)['module' => 'moonster_mearicut']) ?: []) > 0;
	}

	private static function _createPage(): \BaseObject
	{
		if (self::_hasPage() || ModuleModel::isIDExists(self::MID))
		{
			return new \BaseObject;
		}
		$args = new \stdClass;
		$args->module = 'moonster_mearicut';
		$args->mid = self::MID;
		$args->browser_title = '메아리컷';
		$args->layout_srl = -1;
		$args->mlayout_srl = -1;
		$args->menu_srl = 0;
		$args->menu_item_srl = 0;
		$args->module_category_srl = 0;
		$output = ModuleController::getInstance()->insertModule($args);
		return $output->toBool() ? new \BaseObject : $output;
	}
}
