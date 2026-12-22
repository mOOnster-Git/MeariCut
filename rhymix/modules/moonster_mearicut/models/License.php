<?php

namespace Rhymix\Modules\Moonster_mearicut\Models;

use MemberModel;

/**
 * 회원이 메아리컷을 쓸 수 있는지: 회원 상태 → 개인 설정(차단·허용·만료일) → 회원 그룹
 */
class License
{
	/** 개인 설정의 규칙 */
	const RULES = ['group', 'allow', 'block'];

	/**
	 * @return array ok(bool), error(거절 코드), expire(YYYYMMDD 또는 ''), pc_limit, member
	 */
	public static function check(int $member_srl): array
	{
		$config = Config::getConfig();
		$result = ['ok' => false, 'error' => '', 'expire' => '', 'pc_limit' => $config->pc_limit, 'member' => null];

		if (!$config->enabled)
		{
			return ['error' => 'disabled'] + $result;
		}
		$member = $member_srl > 0 ? MemberModel::getMemberInfoByMemberSrl($member_srl) : null;
		if (!$member || empty($member->member_srl) || self::_isSuspended($member))
		{
			return ['error' => 'member'] + $result;
		}
		$result['member'] = $member;

		$row = self::get($member_srl);
		if ($row)
		{
			$result['expire'] = (string)$row->expire_date;
			$result['pc_limit'] = (int)$row->pc_limit ?: $config->pc_limit;
		}
		if ($row && $row->rule === 'block')
		{
			return ['error' => 'blocked'] + $result;
		}
		if ($result['expire'] !== '' && $result['expire'] < date('Ymd'))
		{
			return ['error' => 'expired'] + $result;
		}
		if ($member->is_admin === 'Y' || ($row && $row->rule === 'allow') || self::_inGroups($member_srl, $config->groups))
		{
			$result['ok'] = true;
			return $result;
		}
		return ['error' => 'group'] + $result;
	}

	public static function get(int $member_srl): ?object
	{
		$output = executeQuery('moonster_mearicut.getMember', ['member_srl' => $member_srl]);
		return ($output->toBool() && is_object($output->data) && isset($output->data->member_srl)) ? $output->data : null;
	}

	public static function getList(): array
	{
		$output = executeQueryArray('moonster_mearicut.getMembers', new \stdClass);
		return $output->toBool() ? (array)$output->data : [];
	}

	public static function save(int $member_srl, string $rule, string $expire_date, int $pc_limit, string $memo): \BaseObject
	{
		executeQuery('moonster_mearicut.deleteMember', ['member_srl' => $member_srl]);
		return executeQuery('moonster_mearicut.insertMember', [
			'member_srl' => $member_srl,
			'rule' => in_array($rule, self::RULES, true) ? $rule : 'group',
			'expire_date' => $expire_date,
			'pc_limit' => max(0, $pc_limit),
			'memo' => mb_substr($memo, 0, 200),
			'regdate' => date('YmdHis'),
		]);
	}

	public static function delete(int $member_srl): void
	{
		executeQuery('moonster_mearicut.deleteMember', ['member_srl' => $member_srl]);
	}

	/** 탈퇴한 회원의 기록을 모두 지운다 */
	public static function forget(int $member_srl): void
	{
		foreach (['deleteMember', 'deleteMemberPcs', 'deleteMemberTickets'] as $query)
		{
			executeQuery('moonster_mearicut.' . $query, ['member_srl' => $member_srl]);
		}
	}

	/** 라이믹스에서 로그인할 수 없는 회원은 앱도 못 쓴다 */
	private static function _isSuspended(object $member): bool
	{
		return ($member->denied ?? 'N') === 'Y'
			|| (!empty($member->limit_date) && substr($member->limit_date, 0, 8) >= date('Ymd'));
	}

	private static function _inGroups(int $member_srl, array $groups): bool
	{
		return $groups && array_intersect($groups, array_map('intval', array_keys(MemberModel::getMemberGroups($member_srl) ?: [])));
	}
}
