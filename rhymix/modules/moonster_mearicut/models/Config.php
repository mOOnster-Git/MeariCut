<?php

namespace Rhymix\Modules\Moonster_mearicut\Models;

use ModuleController;
use ModuleModel;

/**
 * 모듈 설정 (사이트마다 DB 모듈 설정에 저장)
 */
class Config
{
	/** 실행 버튼을 누른 뒤 PC 앱이 받아 갈 때까지의 시간(초) */
	const TICKET_TTL = 120;
	/** 설치파일: 코드가 없는 공개 저장소의 고정 주소 */
	const DOWNLOAD_URL = 'https://github.com/mOOnster-Git/MeariCut-releases/releases/download/mearicut2/MeariCut2_Setup.exe';

	protected static $_cache = null;

	public static function getConfig(): object
	{
		if (self::$_cache === null)
		{
			$saved = ModuleModel::getModuleConfig('moonster_mearicut') ?: new \stdClass;
			$config = new \stdClass;
			$config->enabled = !isset($saved->enabled) || (bool)$saved->enabled;
			$config->groups = array_map('intval', (array)($saved->groups ?? []));
			$config->pc_limit = (int)($saved->pc_limit ?? 2);
			$config->pass_hours = (int)($saved->pass_hours ?? 24);
			$config->direct_open = !empty($saved->direct_open);
			$config->download_url = (string)($saved->download_url ?? '') ?: self::DOWNLOAD_URL;
			self::$_cache = $config;
		}
		return self::$_cache;
	}

	public static function setConfig(object $config): \BaseObject
	{
		$output = ModuleController::getInstance()->insertModuleConfig('moonster_mearicut', $config);
		if ($output->toBool())
		{
			self::$_cache = null;
		}
		return $output;
	}
}
